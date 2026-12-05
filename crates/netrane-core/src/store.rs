//! Persistent schema-1 settings. Supports only the documented scalar TOML subset.
use crate::config::{BackendPreference, Settings};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_BYTES: u64 = 16 * 1024;
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub fn encode(settings: &Settings) -> io::Result<String> {
    settings
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    Ok(format!(
        "schema_version = {}\nbackend = \"{}\"\nrollback_on_failure = {}\ndriver_disabled = {}\n",
        settings.schema_version,
        settings.backend.name(),
        settings.rollback_on_failure,
        settings.driver_disabled,
    ))
}

pub fn decode(input: &str) -> io::Result<Settings> {
    if input.len() as u64 > MAX_BYTES {
        return Err(invalid("configuration too large"));
    }
    let mut schema_version = None;
    let mut backend = None;
    let mut rollback_on_failure = None;
    let mut driver_disabled = None;
    for (index, line) in input.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid(format!("invalid setting at line {}", index + 1)))?;
        let value = value.trim();
        match key.trim() {
            "schema_version" if schema_version.is_none() => {
                schema_version = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| invalid("invalid schema"))?,
                );
            }
            "backend" if backend.is_none() => {
                let name = value
                    .strip_prefix('"')
                    .and_then(|value| value.strip_suffix('"'))
                    .ok_or_else(|| invalid("backend must be a quoted string"))?;
                backend = Some(
                    name.parse::<BackendPreference>()
                        .map_err(|error| invalid(error.to_string()))?,
                );
            }
            "rollback_on_failure" if rollback_on_failure.is_none() => {
                rollback_on_failure = Some(parse_bool(value)?);
            }
            "driver_disabled" if driver_disabled.is_none() => {
                driver_disabled = Some(parse_bool(value)?);
            }
            _ => {
                return Err(invalid(format!(
                    "unknown or duplicate key at line {}",
                    index + 1
                )));
            }
        }
    }
    let settings = Settings {
        schema_version: schema_version.ok_or_else(|| invalid("missing schema_version"))?,
        backend: backend.ok_or_else(|| invalid("missing backend"))?,
        rollback_on_failure: rollback_on_failure
            .ok_or_else(|| invalid("missing rollback_on_failure"))?,
        driver_disabled: driver_disabled.ok_or_else(|| invalid("missing driver_disabled"))?,
    };
    settings
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    Ok(settings)
}

fn parse_bool(value: &str) -> io::Result<bool> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(invalid("expected true or false")),
    }
}

pub fn load(path: &Path) -> io::Result<Settings> {
    let mut input = String::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut input)?;
    decode(&input)
}

/// Creates a new configuration, never overwriting an existing file.
pub fn initialize(path: &Path, settings: &Settings) -> io::Result<()> {
    write_atomic(path, settings, false)
}

/// Replaces an existing, valid configuration. Callers must serialize writers.
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    load(path)?;
    write_atomic(path, settings, true)
}

fn write_atomic(path: &Path, settings: &Settings, replace: bool) -> io::Result<()> {
    let contents = encode(settings)?;
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| invalid("missing filename"))?;
    let mut temporary = None;
    for _ in 0..32 {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let mut filename = name.to_os_string();
        filename.push(format!(".{}.{}.tmp", std::process::id(), id));
        let candidate = parent.join(filename);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temporary = Some((candidate, file));
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    let (temporary, mut file) =
        temporary.ok_or_else(|| invalid("temporary filename unavailable"))?;
    let result = (|| {
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if replace {
            fs::rename(&temporary, path)?;
        } else {
            // Atomic create-if-absent, including when another writer wins the race.
            fs::hard_link(&temporary, path)?;
        }
        Ok(())
    })();
    let _ = fs::remove_file(&temporary);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("netrane-store-{}-{id}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn roundtrip_all_settings() {
        let settings = Settings {
            backend: BackendPreference::Native,
            rollback_on_failure: false,
            driver_disabled: true,
            ..Settings::default()
        };
        assert_eq!(decode(&encode(&settings).unwrap()).unwrap(), settings);
    }

    #[test]
    fn invalid_or_duplicate_configuration_is_rejected() {
        let valid = encode(&Settings::default()).unwrap();
        assert!(decode(&format!("{valid}backend = \"auto\"\n")).is_err());
        assert!(decode(&format!("{valid}unknown = true\n")).is_err());
        assert!(decode(&valid.replace("schema_version = 1", "schema_version = 2")).is_err());
        assert!(decode(&valid.replace("driver_disabled = false", "driver_disabled = 1")).is_err());
        assert!(decode("schema_version = 1").is_err());
        assert!(decode(&" ".repeat(MAX_BYTES as usize + 1)).is_err());
    }

    #[test]
    fn creates_and_replaces_without_overwriting_on_init() {
        let dir = TestDir::new();
        let path = dir.0.join("netrane.toml");
        let initial = Settings::default();
        initialize(&path, &initial).unwrap();
        let changed = Settings {
            backend: BackendPreference::Native,
            ..initial
        };
        assert!(initialize(&path, &changed).is_err());
        assert_eq!(load(&path).unwrap(), initial);
        save(&path, &changed).unwrap();
        assert_eq!(load(&path).unwrap(), changed);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn invalid_existing_file_is_not_replaced() {
        let dir = TestDir::new();
        let path = dir.0.join("netrane.toml");
        fs::write(&path, "broken").unwrap();
        assert!(save(&path, &Settings::default()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "broken");
    }
}
