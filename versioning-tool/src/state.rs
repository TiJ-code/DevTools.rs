use crate::config::ConfigError;
use quick_xml::{events::{BytesText, Event}, Reader, Writer};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::{fs, io};
use thiserror::Error;
use versioning_api::{render, NumericVersion, RenderFormat, VersionState, VersioningConfig, VersioningRule};

#[cfg(test)]
mod tests;

#[derive(Debug, Error)]
pub enum StateError {
    #[error(transparent)]
    IO(#[from] io::Error),

    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),

    #[error("no configured version file matched")]
    NoMatchingFile,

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

        let (first_rule, first_path) = matches.first().ok_or(StateError::NoMatchingFile)?;
        let first_content = fs::read_to_string(first_path)?;
        let version = extract_version(first_rule, first_path, &first_content)?;

        for (rule, path) in matches.iter().skip(1) {
            let content = fs::read_to_string(path)?;
            let other = extract_version(rule, path, &content)?;
            if other.trim() != version.trim() {
                return Err(StateError::InvalidVersion {
                    path: path.clone(),
                    value: other,
                    reason: format!("does not agree with {}", first_path.display())
                });
            }
        }

        let numeric: NumericVersion = version
            .trim()
            .trim_end_matches("-SNAPSHOT")
            .parse::<NumericVersion>()
            .map_err(|reason| StateError::InvalidVersion {
                path: first_path.clone(),
                value: version.clone(),
                reason
            })?;

        let snapshot = version.trim().ends_with("-SNAPSHOT");

        let phase = config.phases.values()
            .find(|phase| format_matches(&phase.file_format, &version))
            .or_else(|| config.initial_phase())
            .ok_or_else(|| StateError::WriteFailed {
                path: first_path.clone(),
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

        if matches.is_empty() {
            return Err(StateError::NoMatchingFile);
        }

        let replacement = render(state, RenderFormat::File);
        for (rule, path) in matches {
            let original = fs::read_to_string(&path)?;
            let updated = replace_version(rule, &path, &original, &replacement)?;
            fs::write(&path, updated).map_err(|error| StateError::WriteFailed {
                path: path.clone(),
                reason: error.to_string()
            })?;
        }
        Ok(())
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
    if let Some(xpath) = &rule.xpath {
        let value = xml_value_at_xpath(xpath, content).ok_or_else(|| {
            StateError::VersionNotFound { path: path.to_path_buf() }
        })?;
        return Ok(format!("{}{}{}", rule.xpath_prefix.as_deref().unwrap_or(""), value, rule.xpath_uri.as_deref().unwrap_or("")));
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
    if let Some(xpath) = &rule.xpath {
        return replace_xml_value(xpath, content, replacement).ok_or_else(|| StateError::WriteFailed {
            path: path.to_path_buf(),
            reason: "XPath did not match a text element".to_owned()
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

fn xpath_segments(xpath: &str) -> Option<Vec<String>> {
    let segments = xpath.split('/').filter(|segment| !segment.is_empty()).collect::<Vec<_>>();
    (!segments.is_empty() && segments.iter().all(|segment| {
        segment.chars().all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '-')
    })).then_some(segments.into_iter().map(str::to_owned).collect())
}

fn xml_value_at_xpath(xpath: &str, content: &str) -> Option<String> {
    let segments = xpath_segments(xpath)?;
    let mut reader = Reader::from_str(content);
    let mut stack = Vec::new();
    let mut value = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(event) => stack.push(event.name().as_ref().to_owned()),
            Event::Text(event) if stack == segments => {
                value = Some(quick_xml::escape::unescape(
                    event.as_ref()
                ).ok()?.into_owned())
            }
            Event::End(_) => { stack.pop(); }
            Event::Eof => break,
            _ => {}
        }
    }
    value
}

fn replace_xml_value(xpath: &str, content: &str, replacement: &str) -> Option<String> {
    let segments = xpath_segments(xpath)?;
    let mut reader = Reader::from_str(content);
    let mut writer = Writer::new(Vec::with_capacity(content.len() + replacement.len()));
    let mut stack = Vec::new();
    let mut replaced = false;
    loop {
        match reader.read_event().ok()? {
            Event::Start(event) => {
                stack.push(event.name().as_ref().to_owned());
                writer.write_event(Event::Start(event)).ok()?;
            }
            Event::Text(_) if !replaced && stack == segments => {
                writer.write_event(Event::Text(BytesText::new(replacement))).ok()?;
                replaced = true;
            }
            Event::End(event) => {
                writer.write_event(Event::End(event)).ok()?;
                stack.pop();
            }
            Event::Eof => break,
            event => writer.write_event(event).ok()?,
        }
    }
    replaced.then(|| String::from_utf8(writer.into_inner()).ok()).flatten()
}

fn format_matches(format: &str, value: &str) -> bool {
    let escaped = format
        .replace("{#id}", "ZZIDZZ")
        .replace("{#numeric-version}", "ZZVERSIONZZ")
        .replace("{!#snapshot}", "ZZSNAPSHOTZZ")
        .replace("{#snapshot}", "ZZSNAPSHOT_VALUEZZ");
    let escaped = regex::escape(&escaped)
        .replace("ZZIDZZ", r"[^-]+")
        .replace("ZZVERSIONZZ", r"\d+\.\d+\.\d+")
        .replace("ZZSNAPSHOTZZ", "SNAPSHOT")
        .replace("ZZSNAPSHOT_VALUEZZ", r"[A-Za-z0-9._-]+");
    let escaped = escaped.replace(r"\[", "(?:").replace(r"\]", ")?");
    Regex::new(&format!("^{escaped}$"))
        .map(|regex| regex.is_match(value.trim()))
        .unwrap_or(false)
}
