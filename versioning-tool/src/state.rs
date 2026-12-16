use crate::config::ConfigError;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::{fs, io};
use thiserror::Error;
use versioning_api::{NumericVersion, VersionState, VersioningConfig, VersioningRule};

#[derive(Debug, Error)]
pub enum StateError {
    #[error(transparent)]
    IO(#[from] io::Error),

    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),

    #[error("no configured version file matched")]
    NoMatchingFile,

    #[error("multiple configured files matched: {0}")]
    MultipleMatches(String),

    #[error("could not extract a version from {path}")]
    VersionNotFound {
        path: PathBuf
    },

    #[error("invalid version `{value}` in {path}: {reason}")]
    InvalidVersion {
        path: PathBuf,
        value: String,
        reason: String
    },

    #[error("version rule `{rule}` requires XPath extraction, which is not implemented yet lol")]
    XPathNotImplemented {
        rule: String
    },

    #[error("cannot write version to {path}: {reason}")]
    WriteFailed {
        path: PathBuf,
        reason: String
    }
}

#[derive(Debug, Clone)]
pub struct VersionStore {
    root: PathBuf
}

impl VersionStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        return Self {
            root: root.into()
        };
    }

    pub fn read(
        &self,
        config: &VersioningConfig
    ) -> Result<VersionState, StateError> {
        let matches = self.find_matches(config)?;

        let (rule, path) = match matches.as_slice() {
            [] => return Err(StateError::NoMatchingFile),
            [(rule, path)] => (rule, path),
            many => {
                let paths = many
                    .iter()
                    .map(|(_, path)| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");

                return Err(StateError::MultipleMatches(paths));
            }
        };

        let content = fs::read_to_string(path)?;
        let version = extract_version(rule, path, &content)?;

        let numeric: NumericVersion = version
            .trim()
            .trim_end_matches("-SNAPSHOT")
            .parse::<NumericVersion>()
            .map_err(|reason| StateError::InvalidVersion {
                path: path.clone(),
                value: version.clone(),
                reason
            })?;

        let snapshot = version.trim().ends_with("-SNAPSHOT");

        let phase = config
            .initial_phase()
            .ok_or_else(|| StateError::WriteFailed {
                path: path.clone(),
                reason: format!(
                    "initial phase '{}' does not exist",
                    config.initial_phase_id
                )
            })?
            .clone();

        return Ok(VersionState {
            phase,
            numeric,
            snapshot
        });
    }

    pub fn write(
        &self,
        config: &VersioningConfig,
        state: &VersionState
    ) -> Result<(), StateError> {
        let matches = self.find_matches(config)?;

        let (rule, path) = match matches.as_slice() {
            [] => return Err(StateError::NoMatchingFile),
            [(rule, path)] => (rule, path),
            many => {
                let paths = many
                    .iter()
                    .map(|(_, path)| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");

                return Err(StateError::MultipleMatches(paths));
            }
        };

        let original = fs::read_to_string(path)?;
        let updated = replace_version(rule, path, &original, &state.value())?;

        return fs::write(path, updated).map_err(|error| StateError::WriteFailed {
            path: path.clone(),
            reason: error.to_string()
        });
    }

    fn find_matches<'a>(&self, config: &'a VersioningConfig) -> Result<Vec<(&'a VersioningRule, PathBuf)>, StateError> {
        let mut matches = Vec::new();

        for rule in &config.versioning_rules {
            if let Some(root_file) = &rule.root_file {
                let path = self.root.join(root_file);

                if path.is_file() && rule.matches(root_file) {
                    matches.push((rule, path));
                }

                continue;
            }

            collect_matching_files(&self.root, rule, &mut matches)?;
        }

        return Ok(matches);
    }
}

fn collect_matching_files<'a>(
    root: &Path,
    rule: &'a VersioningRule,
    matches: &mut Vec<(&'a VersioningRule, PathBuf)>
) -> Result<(), StateError> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            collect_matching_files(&path, rule, matches)?;
            continue;
        }

        let relative = path
            .strip_prefix(root)
            .map_err(io::Error::other)?
            .to_string_lossy()
            .replace('\\', "/");

        if rule.matches(&relative) {
            matches.push((rule, path));
        }
    }

    return Ok(());
}

fn extract_version(
    rule: &VersioningRule,
    path: &Path,
    content: &str
) -> Result<String, StateError> {
    if rule.use_xpath() {
        return Err(StateError::XPathNotImplemented {
            rule: rule.name.clone(),
        });
    }

    let regex = rule.version_regex.as_ref().ok_or_else(|| {
        StateError::VersionNotFound {
            path: path.to_path_buf()
        }
    })?;

    let captures = regex.captures(content).ok_or_else(|| {
        StateError::VersionNotFound {
            path: path.to_path_buf()
        }
    })?;

    return captures
        .get(1)
        .map(|capture| capture.as_str().to_owned())
        .ok_or_else(|| StateError::VersionNotFound {
            path: path.to_path_buf()
        });
}

fn replace_version(
    rule: &VersioningRule,
    path: &Path,
    content: &str,
    replacement: &str
) -> Result<String, StateError> {
    if rule.use_xpath() {
        return Err(StateError::XPathNotImplemented {
            rule: rule.name.clone(),
        });
    }

    let regex: &Regex = rule.version_regex.as_ref().ok_or_else(|| {
        StateError::WriteFailed {
            path: path.to_path_buf(),
            reason: "rule has no version regex".to_owned()
        }
    })?;

    let captures = regex.captures(content).ok_or_else(|| {
        StateError::WriteFailed {
            path: path.to_path_buf(),
            reason: "version regex did not match".to_owned()
        }
    })?;

    let capture = captures
        .get(1)
        .ok_or_else(|| StateError::WriteFailed {
            path: path.to_path_buf(),
            reason: "version regex has no capture group".to_owned()
        })?;

    let mut result: String = String::with_capacity(content.len() + replacement.len());
    result.push_str(&content[..capture.start()]);
    result.push_str(replacement);
    result.push_str(&content[capture.end()..]);

    return Ok(result);
}
