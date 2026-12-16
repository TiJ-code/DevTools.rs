pub mod model;
pub mod config;
pub mod format;

pub use config::{Phase, VersioningConfig, VersioningRule};
pub use format::{render, FormatTemplate, RenderFormat};
pub use model::{NumericVersion, VersionState};

#[derive(Debug, thiserror::Error)]
pub enum VersioningError {
    #[error("{0}")]
    Invalid(String),

    #[error(transparent)]
    Io(#[from] std::io::Error)
}

pub trait VersioningOperations {
    fn read(&self) -> Result<VersionState, VersioningError>;
    fn write(&self, state: VersionState) -> Result<(), VersioningError>;
    fn bump(&self, component: &str) -> Result<VersionState, VersioningError>;
    fn release(&self, component: &str) -> Result<VersionState, VersioningError>;
    fn set(&self, phase_id: &str, version: NumericVersion, snapshot: bool) -> Result<VersionState, VersioningError>;
    fn phase(&self, target: &str, force: bool) -> Result<VersionState, VersioningError>;
}
