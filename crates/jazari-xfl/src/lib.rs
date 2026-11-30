//! XFL reader and document model for Al-Jazari.
//!
//! [`model`] is the in-memory authoring document. [`open`] reads an XFL
//! folder or a CS5+ `.fla` archive into it and returns an [`ImportReport`]
//! next to the [`model::Document`]. [`write_fla`] and [`write_folder`] save
//! the part of the model the editor makes so far ([`check_writable`] says
//! whether a document fits). This crate has no SWF, GUI or Ruffle
//! dependency.
//!
//! See `docs/ARCHITECTURE.md`, section 5, and `docs/research/xfl-format.md`.

#![warn(missing_docs)]

mod error;
pub mod model;
mod reader;
mod report;
mod writer;

pub use error::{Error, Result};
pub use model::Document;
pub use reader::{open, open_fla, open_folder, sniff};
pub use report::{ImportReport, ImportWarning, LayerRef, Location, TimelineRef, WarningKind};
pub use writer::{CREATOR_PREFIX, WriteError, check_writable, write_fla, write_folder};
