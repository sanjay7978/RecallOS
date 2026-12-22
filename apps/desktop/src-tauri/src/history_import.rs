mod contract;
mod library;

pub use library::{ImportResult, ImportService, Preview};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportError {
    CannotRead,
    FileTooLarge,
    InvalidExport,
    UnsafeRecord,
    ConflictingVisit,
    StalePreview,
    ConsentRequired,
    LibraryUnavailable,
}
