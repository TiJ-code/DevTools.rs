use std::collections::HashMap;

use regex::Regex;

use crate::format::FormatTemplate;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phase {
    pub id: String,
    pub name: String,
    pub next_phase_id: Option<String>,
    pub display_format: String,
    pub file_format: String,
    pub display_template: FormatTemplate,
    pub file_template: FormatTemplate
}

impl Phase {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        next_phase_id: Option<String>,
        display_format: impl Into<String>,
        file_formatt: impl Into<String>
    ) -> Result<Self, String> {
        let display_format = display_format.into();
        let file_format = file_formatt.into();

        return Ok(Self {
            id: id.into(),
            name: name.into(),
            next_phase_id,
            display_template: FormatTemplate::parse(&display_format)?,
            file_template: FormatTemplate::parse(&file_format)?,
            display_format,
            file_format
        });
    }

    pub fn has_next_phase(&self) -> bool {
        return self.next_phase_id.is_some();
    }
}

#[derive(Debug, Clone)]
pub struct VersioningConfig {
    pub version: u32,
    pub initial_phase_id: String,
    pub phases: HashMap<String, Phase>,
    pub versioning_rules: Vec<VersioningRule>
}

impl VersioningConfig {
    pub fn initial_phase(&self) -> Option<&Phase> {
        return self.phases.get(&self.initial_phase_id);
    }

    pub fn phase(&self, id: &str) -> Option<&Phase> {
        return self.phases.get(id);
    }

    pub fn phase_count(&self) -> usize {
        return self.phases.len();
    }
}

#[derive(Debug, Clone)]
pub struct VersioningRule {
    pub name: String,
    pub filename_regex: Regex,
    pub version_regex: Option<Regex>,
    pub xpath: Option<String>,
    pub xpath_prefix: Option<String>,
    pub xpath_uri: Option<String>,
    pub root_file: Option<String>
}

impl VersioningRule {
    pub fn new(
        name: impl Into<String>,
        filename_regex: &str,
        version_regex: Option<&str>,
        xpath: Option<String>,
        xpath_prefix: Option<String>,
        xpath_uri: Option<String>,
        root_file: Option<String>
    ) -> Result<Self, String> {
        if version_regex.is_none() && xpath.is_none() {
            return Err("Version rule must define either regex or xpath".to_owned());
        }

        let filename_regex: Regex = Regex::new(&format!(r"^(?:{filename_regex})$"))
            .map_err(|error| error.to_string())?;

        let version_regex: Option<Regex> = version_regex
            .map(|pattern| Regex::new(pattern).map_err(|error| error.to_string()))
            .transpose()?;

        if let Some(regex) = &version_regex {
            if regex.captures_len() != 2 {
                return Err("Version regex must have exactly one group".to_owned());
            }
        }

        return Ok(Self {
            name: name.into(),
            filename_regex,
            version_regex,
            xpath,
            xpath_prefix,
            xpath_uri,
            root_file
        });
    }

    pub fn matches(&self, path: &str) -> bool {
        return self.filename_regex.is_match(path);
    }

    pub fn use_xpath(&self) -> bool {
        return self.xpath.is_some();
    }
}
