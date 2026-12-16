use std::{fmt, str::FromStr};
use crate::config::Phase;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NumericVersion  {
    pub major: u32,
    pub minor: u32,
    pub patch: u32
}

impl NumericVersion {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch
        }
    }

    pub fn bump(self, component: &str) -> Result<Self, String> {
        match component.to_ascii_lowercase().as_str() {
            "major" => Ok(Self::new(self.major + 1, 0, 0)),
            "minor" => Ok(Self::new(self.major, self.minor + 1, 0)),
            "patch" => Ok(Self::new(self.major, self.patch, self.patch + 1)),
            _ => Err("Bump must be major, minor or patch".to_owned())
        }
    }
}

impl fmt::Display for NumericVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        return write!(
            formatter,
            "{}.{}.{}",
            self.major, self.minor, self.patch
        );
    }
}

impl FromStr for NumericVersion {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = value.split('.').collect();

        if parts.len() != 3 {
            return Err("Version must contain major, minor and patch".to_owned());
        }

        return Ok(Self::new(
            parts[0].parse().map_err(|_| "Invalid major version".to_owned())?,
            parts[1].parse().map_err(|_| "Invalid minor version".to_owned())?,
            parts[2].parse().map_err(|_| "Invalid patch version".to_owned())?,
        ));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionState {
    pub phase: Phase,
    pub numeric: NumericVersion,
    pub snapshot: bool
}

impl VersionState {
    pub fn numeric_version(&self) -> String {
        return self.numeric.to_string();
    }

    pub fn value(&self) -> String {
        return if self.snapshot {
            format!("{}-SNAPSHOT", self.numeric)
        } else {
            self.numeric.to_string()
        };
    }

    pub fn component(&self, name: &str) -> Result<String, String> {
        return match name.to_ascii_lowercase().as_str() {
            "phase" => Ok(self.phase.id.clone()),
            "major" => Ok(self.numeric.major.to_string()),
            "minor" => Ok(self.numeric.minor.to_string()),
            "patch" => Ok(self.numeric.patch.to_string()),
            "numeric-version" => Ok(self.numeric.to_string()),
            "snapshot" => Ok(if self.snapshot {
                "SNAPSHOT".to_owned()
            } else {
                String::new()
            }),
            _ => Err(format!("Unknown version component: {name} | Expected phase, major, minor, patch, numeric-version, or snapshot")),
        };
    }
}