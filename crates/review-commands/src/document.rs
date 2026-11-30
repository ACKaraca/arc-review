//! `arc_review.document.new`: the review document root of a new document, with its title,
//! storage mode, project base point and display unit (RV-FED-001, RV-FED-003, RV-FED-004,
//! RV-FED-026).
//!
//! The command refuses to run in a document that already holds a review document root. The
//! product's new-document wiring calls it with the invocation's `initial` flag, so the root
//! commits as the document's starting content: journaled, rebuilt on recovery, but no undo
//! step, so undo never removes the document's root.

use arc_base::{Error, ObjectId, Result};
use arc_command::{CommandSpec, Context, IdParam, Permission, Registry, UndoBehavior};
use arc_doc::Header;
use review_model::{LengthUnit, REVIEW_DOCUMENT_TYPE, document_values, review_document};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::codes;
use crate::params::{ModeParam, UnitParam};

/// The identifier of the command.
pub const ID: &str = "arc_review.document.new";
const LABEL: &str = "arc-review-cmd-document-new-label";
const DESCRIPTION: &str = "arc-review-cmd-document-new-description";
/// The title a new document takes when none is given.
const DEFAULT_TITLE: &str = "Untitled";

/// Parameters of `arc_review.document.new`. Every parameter is optional.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewParams {
    /// The document title; `Untitled` when absent.
    #[serde(default)]
    pub title: Option<String>,
    /// The linked or packaged storage mode; linked when absent.
    #[serde(default)]
    pub mode: Option<ModeParam>,
    /// The unit federation coordinates are shown in; metre when absent.
    #[serde(default)]
    pub display_unit: Option<UnitParam>,
    /// The project base point in project coordinates; the origin when absent.
    #[serde(default)]
    pub project_base_point: Option<[f64; 3]>,
    /// The coordinate reference system identifier, when one is known.
    #[serde(default)]
    pub project_crs: Option<String>,
}

/// What `arc_review.document.new` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NewResult {
    /// The review document root.
    pub document: IdParam,
    /// The document title.
    pub title: String,
    /// The storage mode.
    pub mode: ModeParam,
    /// The display unit.
    pub display_unit: UnitParam,
    /// The project base point in project coordinates.
    pub project_base_point: [f64; 3],
    /// The coordinate reference system identifier, when one is known.
    pub project_crs: Option<String>,
    /// The model sources of the new federation: none.
    pub sources: u64,
}

fn new_document(ctx: &mut Context<'_>, params: NewParams) -> Result<NewResult> {
    if review_document(ctx.snapshot()).is_some() {
        return Err(Error::new(codes::DOCUMENT_EXISTS));
    }
    let title = params.title.unwrap_or_else(|| DEFAULT_TITLE.to_owned());
    let mode = params.mode.unwrap_or(ModeParam::Linked);
    let display_unit = params
        .display_unit
        .map_or(LengthUnit::Metre, UnitParam::unit);
    let base_point = params.project_base_point.unwrap_or([0.0; 3]);
    if !base_point.into_iter().all(f64::is_finite) {
        return Err(Error::new(codes::PARAM_INVALID).with_detail("what", "project_base_point"));
    }
    if params.project_crs.as_deref().is_some_and(str::is_empty) {
        return Err(Error::new(codes::PARAM_INVALID).with_detail("what", "project_crs"));
    }
    let id: ObjectId = ctx.new_id();
    let txn = ctx.txn()?;
    txn.create(
        REVIEW_DOCUMENT_TYPE,
        id,
        Header {
            name: Some(title.clone()),
            ..Header::default()
        },
        document_values(
            &title,
            mode.mode(),
            base_point,
            params.project_crs.as_deref(),
            display_unit,
        ),
    )?;
    Ok(NewResult {
        document: IdParam(id),
        title,
        mode,
        display_unit: UnitParam::from(display_unit),
        project_base_point: base_point,
        project_crs: params.project_crs,
        sources: 0,
    })
}

/// Registers `arc_review.document.new`.
///
/// # Errors
///
/// `cmd.duplicate` when a command of this identifier is already registered.
pub fn register(registry: &mut Registry) -> Result<()> {
    registry.register(
        CommandSpec::new(ID, LABEL, DESCRIPTION, new_document)
            .with_undo(UndoBehavior::Undoable)
            .with_permissions([Permission::Edit]),
    )
}
