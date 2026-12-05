#![forbid(unsafe_code)]

pub mod async_net;
pub mod cancellation;
pub mod config;
pub mod events;
pub mod net;
pub mod resources;
pub mod runtime;
pub mod statistics;
pub mod store;
pub mod task_group;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    MacOs,
    Other,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::MacOs => "macos",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Available,
    NotImplemented,
}

impl Availability {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::NotImplemented => "not-implemented",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capability {
    pub name: &'static str,
    pub availability: Availability,
}

pub const CAPABILITIES: &[Capability] = &[
    Capability {
        name: "capability-report",
        availability: Availability::Available,
    },
    Capability {
        name: "telegram",
        availability: Availability::NotImplemented,
    },
    Capability {
        name: "packet",
        availability: Availability::NotImplemented,
    },
    Capability {
        name: "stream",
        availability: Availability::NotImplemented,
    },
    Capability {
        name: "dns",
        availability: Availability::NotImplemented,
    },
    Capability {
        name: "proxy",
        availability: Availability::NotImplemented,
    },
    Capability {
        name: "tunnel",
        availability: Availability::NotImplemented,
    },
    Capability {
        name: "diagnostics",
        availability: Availability::NotImplemented,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn capability_names_are_unique() {
        let names: HashSet<_> = CAPABILITIES.iter().map(|item| item.name).collect();
        assert_eq!(names.len(), CAPABILITIES.len());
    }

    #[test]
    fn unfinished_engines_are_not_advertised_as_available() {
        let available: Vec<_> = CAPABILITIES
            .iter()
            .filter(|item| item.availability == Availability::Available)
            .map(|item| item.name)
            .collect();
        assert_eq!(available, ["capability-report"]);
    }

    #[test]
    fn platform_names_are_distinct() {
        let names = [
            Platform::Windows.name(),
            Platform::Linux.name(),
            Platform::MacOs.name(),
            Platform::Other.name(),
        ];
        assert_eq!(names.into_iter().collect::<HashSet<_>>().len(), 4);
    }
}
