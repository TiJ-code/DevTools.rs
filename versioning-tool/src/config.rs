use libxml::{
    parser::Parser,
    schemas::{SchemaParserContext, SchemaValidationContext},
};
use std::{collections::HashMap, fs, path::Path};

use quick_xml::de::from_str;
use serde::Deserialize;
use thiserror::Error;
use versioning_api::{Phase, VersioningConfig, VersioningRule};

const CONFIG_XSD: &str = include_str!("../resources/config.xsd");

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not read configuration file {path}: {source}")]
    IO {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("configuration does not conform to config.xsd: {0}")]
    Schema(String),

    #[error(transparent)]
    Parse(#[from] quick_xml::DeError),

    #[error("invalid configuration: {0}")]
    Invalid(String),
}

#[derive(Debug, Deserialize)]
#[serde(rename = "config")]
struct RawConfig {
    #[serde(rename = "@version")]
    version: u32,

    phases: RawPhases,

    rules: RawRules,
}

#[derive(Debug, Deserialize)]
struct RawPhases {
    #[serde(rename = "@initialId")]
    initial_id: String,

    #[serde(rename = "phase", default)]
    phases: Vec<RawPhase>,
}

#[derive(Debug, Deserialize)]
struct RawPhase {
    #[serde(rename = "@id")]
    id: String,

    name: RawName,

    next: RawNext,

    formats: RawFormats,
}

#[derive(Debug, Deserialize)]
struct RawName {
    #[serde(rename = "$text")]
    value: String,
}

#[derive(Debug, Deserialize)]
struct RawNext {
    #[serde(rename = "@id")]
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawFormats {
    #[serde(rename = "format", default)]
    formats: Vec<RawFormat>,
}

#[derive(Debug, Deserialize)]
struct RawFormat {
    #[serde(rename = "@type")]
    format_type: String,

    text: RawText,
}

#[derive(Debug, Deserialize)]
struct RawText {
    #[serde(rename = "$text")]
    value: String,
}

#[derive(Debug, Deserialize)]
struct RawRules {
    #[serde(rename = "rule", default)]
    rules: Vec<RawRule>,
}

#[derive(Debug, Deserialize)]
struct RawRule {
    #[serde(rename = "@name")]
    name: String,

    #[serde(rename = "@root")]
    root_file: Option<String>,

    filename: RawFilename,

    version: RawVersion,
}

#[derive(Debug, Deserialize)]
struct RawFilename {
    #[serde(rename = "@regex")]
    regex: String,
}

#[derive(Debug, Deserialize)]
struct RawVersion {
    #[serde(rename = "@xpath")]
    xpath: Option<String>,
    #[serde(rename = "@regex")]
    regex: Option<String>,
    #[serde(rename = "@prefix")]
    xpath_prefix: Option<String>,
    #[serde(rename = "@uri")]
    xpath_uri: Option<String>,
}

pub fn load_file(path: impl AsRef<Path>) -> Result<versioning_api::VersioningConfig, ConfigError> {
    let path: &Path = path.as_ref();

    let xml = fs::read_to_string(path).map_err(|source| ConfigError::IO {
        path: path.display().to_string(),
        source,
    })?;

    return parse(&xml);
}

pub fn parse(xml: &str) -> Result<VersioningConfig, ConfigError> {
    validate_xsd(&xml)?;
    return parse_validated_xml(xml);
}

fn parse_validated_xml(xml: &str) -> Result<versioning_api::VersioningConfig, ConfigError> {
    let raw: RawConfig = from_str(xml)?;
    return convert_and_validate(raw);
}

fn convert_and_validate(raw: RawConfig) -> Result<VersioningConfig, ConfigError> {
    let mut phases: HashMap<_, _> = HashMap::new();

    for raw_phase in raw.phases.phases {
        if phases.contains_key(&raw_phase.id) {
            return Err(ConfigError::Invalid(format!(
                "duplicate phase id: {}",
                raw_phase.id
            )));
        }

        let display_format = find_format(&raw_phase, "display")?;
        let file_format = find_format(&raw_phase, "file")?;

        let phase = Phase::new(
            raw_phase.id.clone(),
            raw_phase.name.value.trim().to_owned(),
            raw_phase.next.id,
            display_format,
            file_format,
        )
        .map_err(ConfigError::Invalid)?;

        phases.insert(raw_phase.id, phase);
    }

    if phases.is_empty() {
        return Err(ConfigError::Invalid(
            "configuration must define at least one phase".to_string(),
        ));
    }

    if !phases.contains_key(&raw.phases.initial_id) {
        return Err(ConfigError::Invalid(format!(
            "initial phase does not exist: {}",
            raw.phases.initial_id
        )));
    }

    for phase in phases.values() {
        if let Some(next_id) = &phase.next_phase_id {
            if !phases.contains_key(next_id) {
                return Err(ConfigError::Invalid(format!(
                    "phase {} references missing next phase {}",
                    phase.id, next_id
                )));
            }
        }
    }

    let rules: Vec<VersioningRule> = raw
        .rules
        .rules
        .into_iter()
        .map(convert_rule)
        .collect::<Result<Vec<VersioningRule>, ConfigError>>()?;

    return Ok(VersioningConfig {
        version: raw.version,
        initial_phase_id: raw.phases.initial_id,
        phases,
        versioning_rules: rules,
    });
}

fn validate_xsd(xml: &str) -> Result<(), ConfigError> {
    let parser = Parser::default();

    let document = parser
        .parse_string(xml)
        .map_err(|error| ConfigError::Schema(error.to_string()))?;

    let mut schema_context = SchemaParserContext::try_from_buffer(CONFIG_XSD)
        .map_err(|errors| ConfigError::Schema(format_schema_errors(&errors)))?;

    let mut validation_context = SchemaValidationContext::from_parser(&mut schema_context)
        .map_err(|errors| ConfigError::Schema(format_schema_errors(&errors)))?;

    validation_context
        .validate_document(&document)
        .map_err(|errors| ConfigError::Schema(format_schema_errors(&errors)))
}

fn format_schema_errors(errors: &[libxml::error::StructuredError]) -> String {
    errors
        .iter()
        .filter_map(|error| error.message.as_deref())
        .collect::<Vec<_>>()
        .join("; ")
}

fn find_format(phase: &RawPhase, expected_type: &str) -> Result<String, ConfigError> {
    let matching_formats: Vec<&RawFormat> = phase
        .formats
        .formats
        .iter()
        .filter(|format| format.format_type == expected_type)
        .collect::<Vec<&RawFormat>>();

    return match matching_formats.as_slice() {
        [] => Err(ConfigError::Invalid(format!(
            "phase {} is missing a {expected_type} format",
            phase.id
        ))),

        [format] => Ok(format.text.value.clone()),

        _ => Err(ConfigError::Invalid(format!(
            "phase {} defines multiple {expected_type} formats",
            phase.id
        ))),
    };
}

fn convert_rule(raw: RawRule) -> Result<VersioningRule, ConfigError> {
    let version: RawVersion = raw.version;

    if version.xpath.is_none() && version.regex.is_none() {
        return Err(ConfigError::Invalid(format!(
            "rule {} must define either xpath or regex",
            raw.name
        )));
    }

    return VersioningRule::new(
        raw.name,
        &raw.filename.regex,
        version.regex.as_deref(),
        version.xpath,
        version.xpath_prefix,
        version.xpath_uri,
        raw.root_file,
    )
    .map_err(ConfigError::Invalid);
}
