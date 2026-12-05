use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendPreference {
    Auto,
    #[default]
    Standard,
    Native,
}

impl BackendPreference {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Standard => "standard",
            Self::Native => "native",
        }
    }
}

impl FromStr for BackendPreference {
    type Err = ConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "auto" => Ok(Self::Auto),
            "standard" => Ok(Self::Standard),
            "native" => Ok(Self::Native),
            _ => Err(ConfigError::UnknownBackend(value.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    UnknownBackend(String),
    UnsupportedSchema(u32),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownBackend(value) => write!(f, "unknown backend: {value}"),
            Self::UnsupportedSchema(version) => {
                write!(f, "unsupported configuration schema: {version}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub schema_version: u32,
    pub backend: BackendPreference,
    pub rollback_on_failure: bool,
    pub driver_disabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            backend: BackendPreference::Standard,
            rollback_on_failure: true,
            driver_disabled: false,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ConfigError::UnsupportedSchema(self.schema_version));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Standard,
    Native,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BackendAvailability {
    pub standard: bool,
    pub native: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendDecision {
    Disabled,
    Unavailable,
    Selected(Backend),
}

impl BackendDecision {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Unavailable => "unavailable",
            Self::Selected(Backend::Standard) => "standard",
            Self::Selected(Backend::Native) => "native",
        }
    }
}

// Only computes a decision from verified capabilities. It never loads a driver.
pub fn select_backend(
    settings: &Settings,
    availability: BackendAvailability,
) -> Result<BackendDecision, ConfigError> {
    settings.validate()?;
    if settings.driver_disabled {
        return Ok(BackendDecision::Disabled);
    }
    let backend = match settings.backend {
        BackendPreference::Auto if availability.standard => Some(Backend::Standard),
        BackendPreference::Auto if availability.native => Some(Backend::Native),
        BackendPreference::Standard if availability.standard => Some(Backend::Standard),
        BackendPreference::Native if availability.native => Some(Backend::Native),
        _ => None,
    };
    Ok(backend.map_or(BackendDecision::Unavailable, BackendDecision::Selected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_is_default_and_rollback_enabled() {
        let settings = Settings::default();
        assert_eq!(settings.backend, BackendPreference::Standard);
        assert!(settings.rollback_on_failure);
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn unknown_schema_is_rejected() {
        let settings = Settings {
            schema_version: SCHEMA_VERSION + 1,
            ..Settings::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn parses_only_known_backend_names() {
        assert_eq!("native".parse(), Ok(BackendPreference::Native));
        assert!("other".parse::<BackendPreference>().is_err());
    }

    #[test]
    fn auto_prefers_standard_but_explicit_native_is_respected() {
        let availability = BackendAvailability {
            standard: true,
            native: true,
        };
        let mut settings = Settings {
            backend: BackendPreference::Auto,
            ..Settings::default()
        };
        assert_eq!(
            select_backend(&settings, availability),
            Ok(BackendDecision::Selected(Backend::Standard))
        );
        settings.backend = BackendPreference::Native;
        assert_eq!(
            select_backend(&settings, availability),
            Ok(BackendDecision::Selected(Backend::Native))
        );
    }

    #[test]
    fn explicit_choice_is_never_silently_substituted() {
        let settings = Settings {
            backend: BackendPreference::Native,
            ..Settings::default()
        };
        let availability = BackendAvailability {
            standard: true,
            native: false,
        };
        assert_eq!(
            select_backend(&settings, availability),
            Ok(BackendDecision::Unavailable)
        );
    }

    #[test]
    fn driverless_mode_overrides_all_availability() {
        let settings = Settings {
            driver_disabled: true,
            ..Settings::default()
        };
        let availability = BackendAvailability {
            standard: true,
            native: true,
        };
        assert_eq!(
            select_backend(&settings, availability),
            Ok(BackendDecision::Disabled)
        );
    }
}
