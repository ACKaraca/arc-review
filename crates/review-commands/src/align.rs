//! `arc_review.source.align`: point-pair alignment (RV-FED-022). One to three pairs of
//! corresponding points in project coordinates — where a point of the moving source now lies
//! and where it should lie — solve the rigid transform that best fits the pairs; the command
//! applies it to the source's placement and reports each pair's residual.
//!
//! The command refuses to apply a fit whose residual is beyond the tolerance given, so a known
//! point ends up matching its target within tolerance. A dry run of the command returns the
//! same fit and residuals without changing the document, which is how a user interface shows
//! the residuals before applying them.

use arc_base::{Error, Result};
use arc_command::{CommandSpec, Context, IdParam, Permission, Registry, UndoBehavior};
use review_model::{AlignError, MAX_PAIRS, PointPair, fit_rigid_transform};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::codes;
use crate::sources::{federation, source_position, write_placement};

/// The identifier of the command.
pub const ID: &str = "arc_review.source.align";

/// Parameters of `arc_review.source.align`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AlignParams {
    /// The source the alignment moves.
    pub source: IdParam,
    /// One to three pairs of corresponding points in project coordinates: where a point of
    /// the source now lies, and where it should lie afterwards.
    pub pairs: Vec<PointPairParam>,
    /// The largest residual the fit may leave on a pair, in metres.
    pub tolerance: f64,
}

/// One pair of corresponding points in project coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PointPairParam {
    /// Where the point of the source now lies.
    pub source: [f64; 3],
    /// Where the point should lie afterwards.
    pub target: [f64; 3],
}

/// What `arc_review.source.align` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct AlignResult {
    /// The aligned source, with its placement moved by the fit.
    pub source: IdParam,
    /// The residual of every pair, in metres, in the order the pairs were given.
    pub residuals: Vec<f64>,
    /// The source's placement after the fit: translation, rotation and scale.
    pub placement: PlacementResult,
}

/// The placement of a source as command results report it.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
pub struct PlacementResult {
    /// The translation in project coordinates.
    pub translation: [f64; 3],
    /// The rotation as a unit quaternion in x, y, z, w order.
    pub rotation: [f64; 4],
    /// The positive uniform scale.
    pub scale: f64,
}

fn align(ctx: &mut Context<'_>, params: AlignParams) -> Result<AlignResult> {
    if params.pairs.is_empty() || params.pairs.len() > MAX_PAIRS {
        return Err(Error::new(codes::ALIGN_INVALID).with_detail("reason", "pairs"));
    }
    if !params.tolerance.is_finite() || params.tolerance <= 0.0 {
        return Err(Error::new(codes::ALIGN_INVALID).with_detail("reason", "tolerance"));
    }
    let (_, sources) = federation(ctx)?;
    let position = source_position(&sources, params.source.0)?;
    let pairs: Vec<PointPair> = params
        .pairs
        .iter()
        .map(|pair| PointPair {
            source: pair.source,
            target: pair.target,
        })
        .collect();
    let (transform, residuals) = fit_rigid_transform(&pairs).map_err(|error| {
        let reason = match error {
            AlignError::NonFinite => "non_finite",
            AlignError::Degenerate => "degenerate",
        };
        Error::new(codes::ALIGN_INVALID).with_detail("reason", reason)
    })?;
    let beyond: Vec<f64> = residuals
        .iter()
        .copied()
        .filter(|residual| *residual > params.tolerance)
        .collect();
    if !beyond.is_empty() {
        return Err(Error::new(codes::ALIGN_TOLERANCE)
            .with_arg("tolerance", params.tolerance)
            .with_detail("source", params.source.0.to_string())
            .with_detail(
                "residuals",
                serde_json::to_string(&residuals).unwrap_or_default(),
            ));
    }
    let placement = sources[position]
        .placement
        .apply_rigid(transform.rotation, transform.translation)
        .map_err(|_| Error::new(codes::ALIGN_INVALID).with_detail("reason", "placement"))?;
    let txn = ctx.txn()?;
    write_placement(txn, params.source.0, &placement)?;
    Ok(AlignResult {
        source: params.source,
        residuals,
        placement: PlacementResult {
            translation: placement.translation(),
            rotation: placement.rotation(),
            scale: placement.scale(),
        },
    })
}

/// Registers `arc_review.source.align`.
///
/// # Errors
///
/// `cmd.duplicate` when a command of this identifier is already registered.
pub fn register(registry: &mut Registry) -> Result<()> {
    registry.register(
        CommandSpec::new(
            ID,
            "arc-review-cmd-source-align-label",
            "arc-review-cmd-source-align-description",
            align,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions([Permission::Edit]),
    )
}
