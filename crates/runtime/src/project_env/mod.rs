pub mod detector;
pub mod service;

pub use detector::{
    BoundProject, ProjectDetector, ProjectRuntimeRequirement, ProjectScanResult, SyncAction,
    SyncResult,
};
