//! Model-source commands (area `source`): appending, replacing, disabling and enabling,
//! removing and reordering the sources of a federation, and overriding a source's unit
//! (RV-FED-005, RV-FED-009, RV-FED-010, RV-FED-011, RV-FED-019).
//!
//! Each command is a thin validated command over the document's review root and its model
//! source objects: it reads the federation through the storage codec, writes the fields in
//! the command's transaction, and the commit runs the schema's own validators. All of them
//! are undoable as one step. No command touches a source file: the reference a source holds
//! is only recorded; reading happens in the refresh command, and nothing ever writes to a
//! source.

use arc_base::{Error, ObjectId, Result};
use arc_command::{CommandSpec, Context, IdParam, Permission, Registry, UndoBehavior};
use arc_doc::{FieldPath, Header, Txn};
use review_model::{
    LengthUnit, MODEL_SOURCE_TYPE, ModelSource, Placement, SourceReference, SourceUnits,
    model_sources, reference_value, review_document, source_ids, source_values,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::codes;
use crate::params::{ReferenceParams, UnitParam};

/// The review root of `ctx`'s document with its ordered model sources.
pub(crate) fn federation(ctx: &Context<'_>) -> Result<(ObjectId, Vec<ModelSource>)> {
    let root = review_document(ctx.snapshot()).ok_or_else(|| Error::new(codes::NO_DOCUMENT))?;
    let sources = model_sources(ctx.snapshot(), root)?;
    Ok((root, sources))
}

/// The position of the source `id` in `sources`; `SOURCE_UNKNOWN` when it is not one of them.
pub(crate) fn source_position(sources: &[ModelSource], id: ObjectId) -> Result<usize> {
    sources
        .iter()
        .position(|source| source.id == id)
        .ok_or_else(|| Error::new(codes::SOURCE_UNKNOWN).with_detail("source", id.to_string()))
}

/// The source reference the parameters name, or `NAME_INVALID` for any other combination of
/// fields: the same rule the document schema's validator enforces.
pub(crate) fn source_reference(params: &ReferenceParams) -> Result<SourceReference> {
    let hub = [
        params.hub_project.as_deref(),
        params.hub_file.as_deref(),
        params.hub_version.as_deref(),
    ];
    match (params.path.as_deref(), hub) {
        (Some(path), [None, None, None]) => {
            if path.is_empty() {
                return Err(Error::new(codes::NAME_INVALID).with_detail("what", "path"));
            }
            Ok(SourceReference::Path(path.to_owned()))
        }
        (None, [Some(project), Some(file), Some(version)]) => {
            for (what, value) in [
                ("hub_project", project),
                ("hub_file", file),
                ("hub_version", version),
            ] {
                if value.is_empty() {
                    return Err(Error::new(codes::NAME_INVALID).with_detail("what", what));
                }
            }
            Ok(SourceReference::HubVersion {
                project: project.to_owned(),
                file: file.to_owned(),
                version: version.to_owned(),
            })
        }
        _ => Err(Error::new(codes::NAME_INVALID)
            .with_detail("what", "reference")
            .with_detail(
                "reason",
                "a reference is either a path or all three Hub fields",
            )),
    }
}

/// Writes the root's ordered source list.
fn write_source_list(txn: &mut Txn, root: ObjectId, ids: &[ObjectId]) -> Result<()> {
    txn.modify(
        root,
        FieldPath::new("model_sources"),
        Some(review_model::source_list_value(ids)),
    )
    .map(|_| ())
}

/// Writes a source's placement.
pub(crate) fn write_placement(
    txn: &mut Txn,
    source: ObjectId,
    placement: &Placement,
) -> Result<()> {
    txn.modify(
        source,
        FieldPath::new("placement"),
        Some(review_model::placement_value(placement)),
    )
}

/// Parameters of `arc_review.source.append`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppendParams {
    /// The source's user-facing name.
    pub display_name: String,
    /// The external location the source references.
    pub reference: ReferenceParams,
    /// The unit used when the source declares none; metre when absent.
    #[serde(default)]
    pub assumed_unit: Option<UnitParam>,
}

/// What `arc_review.source.append` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct AppendResult {
    /// The new source.
    pub source: IdParam,
    /// Its position in the federation, zero-based.
    pub position: u64,
    /// The sources of the federation after the append.
    pub sources: u64,
}

fn append(ctx: &mut Context<'_>, params: AppendParams) -> Result<AppendResult> {
    let (root, sources) = federation(ctx)?;
    if params.display_name.is_empty() {
        return Err(Error::new(codes::NAME_INVALID).with_detail("what", "display_name"));
    }
    let reference = source_reference(&params.reference)?;
    let assumed = params
        .assumed_unit
        .map_or(LengthUnit::Metre, UnitParam::unit);
    // The default placement: no rotation, no translation, the unit scale of the assumed unit.
    let placement = Placement::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], assumed.metres_per_unit())
        .map_err(|_| Error::new(codes::PARAM_INVALID).with_detail("what", "assumed_unit"))?;
    let id: ObjectId = ctx.new_id();
    let source = ModelSource {
        id,
        display_name: params.display_name.clone(),
        reference,
        content_hash: None,
        units: SourceUnits {
            declared: None,
            assumed,
            override_unit: None,
        },
        enabled: true,
        placement,
    };
    let position = u64::try_from(sources.len()).unwrap_or(u64::MAX);
    let txn = ctx.txn()?;
    txn.create(
        MODEL_SOURCE_TYPE,
        id,
        Header {
            owner: Some(root),
            name: Some(params.display_name),
            ..Header::default()
        },
        source_values(&source),
    )?;
    let mut ids = source_ids(txn.snapshot(), root)?;
    ids.push(id);
    write_source_list(txn, root, &ids)?;
    Ok(AppendResult {
        source: IdParam(id),
        position,
        sources: u64::try_from(ids.len()).unwrap_or(u64::MAX),
    })
}

/// Parameters of `arc_review.source.replace`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceParams {
    /// The source whose file is replaced.
    pub source: IdParam,
    /// The external location the source references afterwards.
    pub reference: ReferenceParams,
}

/// What `arc_review.source.replace` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ReplaceResult {
    /// The replaced source, with its identifier, placement and position unchanged.
    pub source: IdParam,
    /// The recorded content hash is cleared: the new file's content is read by the next
    /// refresh.
    pub content_hash_cleared: bool,
}

fn replace(ctx: &mut Context<'_>, params: ReplaceParams) -> Result<ReplaceResult> {
    let (_, sources) = federation(ctx)?;
    let position = source_position(&sources, params.source.0)?;
    let reference = source_reference(&params.reference)?;
    if sources[position].reference == reference {
        // The same reference: nothing to change.
        return Ok(ReplaceResult {
            source: params.source,
            content_hash_cleared: false,
        });
    }
    let txn = ctx.txn()?;
    txn.modify(
        params.source.0,
        FieldPath::new("source_reference"),
        Some(reference_value(&reference)),
    )?;
    // The hash on record belongs to the replaced file; a refresh records the new one.
    let cleared = sources[position].content_hash.is_some();
    if cleared {
        txn.modify(params.source.0, FieldPath::new("content_hash"), None)?;
    }
    Ok(ReplaceResult {
        source: params.source,
        content_hash_cleared: cleared,
    })
}

/// Parameters of `arc_review.source.set_enabled`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetEnabledParams {
    /// The source whose enabled state is set.
    pub source: IdParam,
    /// Whether the source is loaded and shown.
    pub enabled: bool,
}

/// What `arc_review.source.set_enabled` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SetEnabledResult {
    /// The source.
    pub source: IdParam,
    /// Its enabled state.
    pub enabled: bool,
}

fn set_enabled(ctx: &mut Context<'_>, params: SetEnabledParams) -> Result<SetEnabledResult> {
    let (_, sources) = federation(ctx)?;
    let position = source_position(&sources, params.source.0)?;
    if sources[position].enabled == params.enabled {
        return Ok(SetEnabledResult {
            source: params.source,
            enabled: params.enabled,
        });
    }
    let txn = ctx.txn()?;
    txn.modify(
        params.source.0,
        FieldPath::new("enabled"),
        Some(arc_doc::Value::Bool(params.enabled)),
    )?;
    Ok(SetEnabledResult {
        source: params.source,
        enabled: params.enabled,
    })
}

/// Parameters of `arc_review.source.remove`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveParams {
    /// The source removed from the federation.
    pub source: IdParam,
}

/// What `arc_review.source.remove` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RemoveResult {
    /// The removed source.
    pub source: IdParam,
    /// The position it had in the federation.
    pub position: u64,
    /// The sources of the federation after the removal.
    pub sources: u64,
}

fn remove(ctx: &mut Context<'_>, params: RemoveParams) -> Result<RemoveResult> {
    let (root, sources) = federation(ctx)?;
    let position = source_position(&sources, params.source.0)?;
    let txn = ctx.txn()?;
    // The reference leaves the list before the object is deleted, so the owning reference
    // never dangles and the deletion rules never touch the review root.
    let mut ids = source_ids(txn.snapshot(), root)?;
    let at = ids
        .iter()
        .position(|id| *id == params.source.0)
        .ok_or_else(|| Error::new(codes::SOURCE_UNKNOWN))?;
    ids.remove(at);
    write_source_list(txn, root, &ids)?;
    txn.delete(params.source.0)?;
    Ok(RemoveResult {
        source: params.source,
        position: u64::try_from(position).unwrap_or(u64::MAX),
        sources: u64::try_from(ids.len()).unwrap_or(u64::MAX),
    })
}

/// Parameters of `arc_review.source.reorder`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReorderParams {
    /// The source moved.
    pub source: IdParam,
    /// The zero-based position the source takes in the federation.
    pub position: u64,
}

/// What `arc_review.source.reorder` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ReorderResult {
    /// The moved source.
    pub source: IdParam,
    /// Its new position in the federation, zero-based.
    pub position: u64,
    /// The sources of the federation, in their new order.
    pub order: Vec<IdParam>,
}

fn reorder(ctx: &mut Context<'_>, params: ReorderParams) -> Result<ReorderResult> {
    let (root, sources) = federation(ctx)?;
    source_position(&sources, params.source.0)?;
    let txn = ctx.txn()?;
    let mut ids = source_ids(txn.snapshot(), root)?;
    let at = ids
        .iter()
        .position(|id| *id == params.source.0)
        .ok_or_else(|| Error::new(codes::SOURCE_UNKNOWN))?;
    if params.position >= u64::try_from(ids.len()).unwrap_or(u64::MAX) {
        return Err(Error::new(codes::POSITION_INVALID)
            .with_detail("source", params.source.0.to_string())
            .with_arg(
                "position",
                i64::try_from(params.position).unwrap_or(i64::MAX),
            ));
    }
    let id = ids.remove(at);
    let target = usize::try_from(params.position).map_err(|_| {
        Error::new(codes::POSITION_INVALID)
            .with_detail("source", params.source.0.to_string())
            .with_arg(
                "position",
                i64::try_from(params.position).unwrap_or(i64::MAX),
            )
    })?;
    ids.insert(target, id);
    write_source_list(txn, root, &ids)?;
    Ok(ReorderResult {
        source: params.source,
        position: params.position,
        order: ids.into_iter().map(IdParam).collect(),
    })
}

/// Parameters of `arc_review.source.set_unit`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetUnitParams {
    /// The source whose unit override is set.
    pub source: IdParam,
    /// The unit override; `null` clears the override and falls back to the declared or
    /// assumed unit.
    pub unit: Option<UnitParam>,
}

/// What `arc_review.source.set_unit` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SetUnitResult {
    /// The source.
    pub source: IdParam,
    /// The unit that interprets the source afterwards.
    pub effective_unit: UnitParam,
    /// The source's placement scale afterwards.
    pub scale: f64,
}

fn set_unit(ctx: &mut Context<'_>, params: SetUnitParams) -> Result<SetUnitResult> {
    let (_, sources) = federation(ctx)?;
    let position = source_position(&sources, params.source.0)?;
    let source = &sources[position];
    let override_unit = params.unit.map(UnitParam::unit);
    if source.units.override_unit == override_unit {
        return Ok(SetUnitResult {
            source: params.source,
            effective_unit: UnitParam::from(source.units.effective()),
            scale: source.placement.scale(),
        });
    }
    let old_effective = source.units.effective();
    let units = SourceUnits {
        override_unit,
        ..source.units
    };
    let new_effective = units.effective();
    // The override rescales the placement so the source's numbers are read in the new unit.
    let factor = new_effective.metres_per_unit() / old_effective.metres_per_unit();
    let placement = source
        .placement
        .rescaled(factor)
        .map_err(|_| Error::new(codes::PARAM_INVALID).with_detail("what", "unit"))?;
    let scale = placement.scale();
    let txn = ctx.txn()?;
    txn.modify(
        params.source.0,
        FieldPath::new("unit_override"),
        override_unit.map(|unit| arc_doc::Value::Enum(unit.code())),
    )?;
    write_placement(txn, params.source.0, &placement)?;
    Ok(SetUnitResult {
        source: params.source,
        effective_unit: UnitParam::from(new_effective),
        scale,
    })
}

/// The identifier of the append command.
pub const APPEND_ID: &str = "arc_review.source.append";
/// The identifier of the replace command.
pub const REPLACE_ID: &str = "arc_review.source.replace";
/// The identifier of the set-enabled command.
pub const SET_ENABLED_ID: &str = "arc_review.source.set_enabled";
/// The identifier of the remove command.
pub const REMOVE_ID: &str = "arc_review.source.remove";
/// The identifier of the reorder command.
pub const REORDER_ID: &str = "arc_review.source.reorder";
/// The identifier of the set-unit command.
pub const SET_UNIT_ID: &str = "arc_review.source.set_unit";

/// Registers the model-source commands.
///
/// # Errors
///
/// `cmd.duplicate` when a command of one of the identifiers is already registered.
pub fn register(registry: &mut Registry) -> Result<()> {
    let edit = [Permission::Edit];
    registry.register(
        CommandSpec::new(
            APPEND_ID,
            "arc-review-cmd-source-append-label",
            "arc-review-cmd-source-append-description",
            append,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions(edit)
        .with_example(serde_json::json!({
            "display_name": "Site model",
            "reference": {"path": "site.ifc"}
        })),
    )?;
    registry.register(
        CommandSpec::new(
            REPLACE_ID,
            "arc-review-cmd-source-replace-label",
            "arc-review-cmd-source-replace-description",
            replace,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions(edit),
    )?;
    registry.register(
        CommandSpec::new(
            SET_ENABLED_ID,
            "arc-review-cmd-source-set-enabled-label",
            "arc-review-cmd-source-set-enabled-description",
            set_enabled,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions(edit),
    )?;
    registry.register(
        CommandSpec::new(
            REMOVE_ID,
            "arc-review-cmd-source-remove-label",
            "arc-review-cmd-source-remove-description",
            remove,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions(edit),
    )?;
    registry.register(
        CommandSpec::new(
            REORDER_ID,
            "arc-review-cmd-source-reorder-label",
            "arc-review-cmd-source-reorder-description",
            reorder,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions(edit),
    )?;
    registry.register(
        CommandSpec::new(
            SET_UNIT_ID,
            "arc-review-cmd-source-set-unit-label",
            "arc-review-cmd-source-set-unit-description",
            set_unit,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions(edit),
    )?;
    Ok(())
}
