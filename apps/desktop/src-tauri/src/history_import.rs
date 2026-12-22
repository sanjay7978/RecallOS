mod contract;
mod library;

pub use library::controls::{Deletion, Page, Scope, Search};
pub use library::notes::{NoteDraft, NotesPage};
pub use library::sessions::{Session, SessionRequest, Timeline};
pub use library::{ImportResult, ImportService, Preview};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportError {
    InvalidFilter,
    InvalidNote,
    NoteUnavailable,
    VisitUnavailable,
    CannotOpenResource,
    CannotRead,
    FileTooLarge,
    InvalidExport,
    UnsafeRecord,
    ConflictingVisit,
    StalePreview,
    ConsentRequired,
    LibraryUnavailable,
}
