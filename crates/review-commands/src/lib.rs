//! The command registry of Arc Review: the document and model-source commands of the review
//! federation, headless. The commands are the only way a review document changes: each one
//! validates its parameters, writes the document in an `arc-doc` transaction, and the commit
//! runs the schema's own validators, so every change is one undo step.
//!
//! The set, registered by [`registry`]:
//!
//! - `arc_review.document.new` ([`document`]): the review document root of a new document;
//! - `arc_review.source.append` ([`sources`]): a new model source at the end of the federation;
//! - `arc_review.source.replace` ([`sources`]): another file for a source, keeping its
//!   identity, placement and position;
//! - `arc_review.source.set_enabled` ([`sources`]): disabling and enabling a source;
//! - `arc_review.source.remove` ([`sources`]): removing a source from the federation;
//! - `arc_review.source.reorder` ([`sources`]): moving a source within the federation's order;
//! - `arc_review.source.set_unit` ([`sources`]): a source's unit override, with the placement
//!   rescaled;
//! - `arc_review.source.align` ([`align`]): point-pair alignment;
//! - `arc_review.federation.refresh` ([`refresh`]): change detection by content hash, the
//!   recorded hashes and the refresh report.
//!
//! No command in this registry writes to a source file: sources are read, never modified
//! (ADR 0001). A test asserts it over the registry (`tests/invariants.rs`).
//!
//! No function in this crate panics.

pub mod align;
pub mod document;
pub mod error;
pub mod params;
pub mod refresh;
pub mod sources;

use arc_base::Result;
use arc_command::Registry;
use arc_doc::TypeRegistry;

/// The document type set: the review document and model source schemas.
///
/// # Errors
///
/// The registry's errors; none occur for these declarations.
pub fn types() -> Result<TypeRegistry> {
    let mut registry = TypeRegistry::new();
    review_model::register_review_types(&mut registry)?;
    Ok(registry)
}

/// The command set of the review federation.
///
/// # Errors
///
/// `cmd.duplicate` when a command of one of the identifiers is already registered; neither
/// occurs for this set.
pub fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    document::register(&mut registry)?;
    sources::register(&mut registry)?;
    align::register(&mut registry)?;
    refresh::register(&mut registry)?;
    Ok(registry)
}
