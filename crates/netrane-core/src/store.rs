//! Persistent schema-1 settings with TOML and JSON serialization.
use crate::config::Settings;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_BYTES: u64 = 16 * 1024;
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn validate_size(input: &str) -> io::Result<()> {
    if input.len() as u64 > MAX_BYTES {
        return Err(invalid("configuration too large"));
    }
    Ok(())
}

fn validate(settings: Settings) -> io::Result<Settings> {
    settings
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    Ok(settings)
}

pub fn encode(settings: &Settings) -> io::Result<String> {
    validate(*settings)?;
    toml::to_string_pretty(settings).map_err(|error| invalid(error.to_string()))
}

pub fn decode(input: &str) -> io::Result<Settings> {
    validate_size(input)?;
    validate(toml::from_str(input).map_err(|error| invalid(error.to_string()))?)
}

pub fn encode_json(settings: &Settings) -> io::Result<String> {
    validate(*settings)?;
    serde_json::to_string_pretty(settings).map_err(|error| invalid(error.to_string()))
}

pub fn decode_json(input: &str) -> io::Result<Settings> {
    validate_size(input)?;
    validate(serde_json::from_str(input).map_err(|error| invalid(error.to_string()))?)
}

fn is_json(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "json")
}

pub fn encode_for_path(path: &Path, settings: &Settings) -> io::Result<String> {
    if is_json(path) {
        encode_json(settings)
    } else {
        encode(settings)
    }
}

pub fn load(path: &Path) -> io::Result<Settings> {
    let mut input = String::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut input)?;
    if is_json(path) {
        decode_json(&input)
    } else {
        decode(&input)
    }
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
    let contents = encode_for_path(path, settings)?;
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
    use crate::config::BackendPreference;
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
    fn json_roundtrip_and_validation() {
        let dir = TestDir::new();
        let path = dir.0.join("settings.json");
        let settings = Settings::default();
        initialize(&path, &settings).unwrap();
        assert_eq!(load(&path).unwrap(), settings);
        assert!(decode_json(r#"{"schema_version":1,"backend":"standard","rollback_on_failure":true,"driver_disabled":false,"unknown":0}"#).is_err());
    }

    #[test]
    fn accepts_toml_inline_comments() {
        let text = encode(&Settings::default())
            .unwrap()
            .replace("schema_version = 1", "schema_version = 1 # version");
        assert_eq!(decode(&text).unwrap(), Settings::default());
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
