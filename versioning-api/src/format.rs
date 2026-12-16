use crate::VersionState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderFormat {
    Display,
    File
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatTemplate {
    parts: Vec<FormatPart>
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FormatPart {
    Text(String),
    Variable(String),
    Optional {
        parts: Vec<FormatPart>,
        primary: String
    }
}

impl FormatTemplate {
    pub fn literal(value: &str) -> Result<Self, String> {
        return Self::parse(value);
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        let mut parts = Vec::new();
        let mut text: String = String::new();
        let chars: Vec<_> = value.chars().collect();
        let mut index: usize = 0;

        while index < chars.len() {
            match chars[index] {
                '\\' if index + 1 < chars.len() && matches!(chars[index + 1], '[' | ']') => {
                    text.push(chars[index + 1]);
                    index += 2;
                }
                '{' => {
                    flush_text(&mut parts, &mut text);

                    let end = value[index..]
                        .find('}')
                        .map(|offset| index + offset)
                        .ok_or_else(|| format!("Unclosed variable in format: {value}"))?;

                    let token: &str = &value[index..=end];

                    let name: &str = token
                        .strip_prefix("{#")
                        .or_else(|| token.strip_prefix("{!#"))
                        .and_then(|token| token.strip_suffix('}'))
                        .ok_or_else(|| format!("Invalid variable in format: {value}"))?;

                    parts.push(FormatPart::Variable(name.to_owned()));
                    index = end + 1;
                }
                '[' => {
                    flush_text(&mut parts, &mut text);

                    let end: usize = value[index + 1..]
                        .find(']')
                        .map(|offset| index + offset + 1)
                        .ok_or_else(|| {
                            format!("Unclosed capture group in format: {value}")
                        })?;

                    let group: &str = &value[index + 1..end];
                    let primaries: Vec<String> = variables(group)
                        .into_iter()
                        .filter_map(|name| {
                            name.strip_prefix('!').map(ToOwned::to_owned)
                        })
                        .collect::<Vec<String>>();

                    if primaries.len() > 1 {
                        return Err(format!(
                            "Capture group has multiple primary variables: {value}"
                        ));
                    }

                    let primary = primaries.into_iter().next().ok_or_else(|| {
                        format!("Capture group needs a primary variable: {value}")
                    })?;

                    parts.push(FormatPart::Optional {
                        parts: Self::parse(group)?.parts,
                        primary
                    });
                }
                character => {
                    text.push(character);
                    index += 1;
                }
            }
        }

        flush_text(&mut parts, &mut text);
        return Ok(Self { parts });
    }

    pub fn render(&self, state: &VersionState) -> String {
        return self.render_with(&|name| match name {
            "name" => Some(state.phase.name.clone()),
            "id" => Some(state.phase.id.clone()),
            "numeric-version" => Some(state.numeric_version()),
            "snapshot" if state.snapshot => Some("SNAPSHOT".to_owned()),
            _ => None
        });
    }

    fn render_with(&self, values: &dyn Fn(&str) -> Option<String>) -> String {
        let mut output: String = String::new();

        for part in &self.parts {
            match part {
                FormatPart::Text(value) => output.push_str(value),

                FormatPart::Variable(name) => {
                    if let Some(value) = values(name) {
                        output.push_str(&value);
                    }
                },

                FormatPart::Optional { parts, primary } => {
                    if values(primary).is_some() {
                        let nested = Self {
                            parts: parts.clone()
                        };

                        output.push_str(&nested.render_with(values));
                    }
                }
            }
        }

        return output;
    }
}

fn flush_text(parts: &mut Vec<FormatPart>, text: &mut String) {
    if !text.is_empty() {
        parts.push(FormatPart::Text(std::mem::take(text)));
    }
}

fn variables(value: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut index: usize = 0;

    while let Some(offset) = value[index..].find('{') {
        let start = index + offset;
        let rest = &value[start..];

        let (prefix, name_start) = if rest.starts_with("{!#") {
            ("!", start + 3)
        } else if rest.starts_with("{#") {
            ("", start + 2)
        } else {
            index = start + 1;
            continue;
        };

        let Some(relative_end) = value[name_start..].find('}') else {
            break;
        };

        let end = name_start + relative_end;
        result.push(format!("{prefix}{}", &value[name_start..end]));
        index = end + 1;
    }

    return result;
}

pub fn render(state: &VersionState, format: RenderFormat) -> String {
    match format {
        RenderFormat::Display => state.phase.display_template.render(state),
        RenderFormat::File => state.phase.file_template.render(state)
    }
}