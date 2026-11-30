//! `arc_review.federation.refresh`: change detection by content hash and the refresh report
//! (RV-FED-013, RV-FED-014, RV-FED-016).
//!
//! The refresh hashes every linked file source through the session's read roots, compares
//! the digest with the one recorded in the document, records the new digest for every source
//! whose content changed, and returns the per-source report. Missing files keep the recorded
//! hash; Hub-referenced sources are skipped until the Hub integration can read them; the
//! per-source detail of the report — items added, removed and changed — grows with the scene
//! caches, where items exist. A dry run of the command returns the same report without
//! changing the document: that is the on-demand change listing.
//!
//! Hashing streams the file in fixed chunks with a cancellation checkpoint between them; no
//! command ever writes to a source file.

use arc_base::{Error, ObjectId, Result};
use arc_command::{CommandSpec, Context, IdParam, Permission, Registry, UndoBehavior};
use arc_doc::{FieldPath, Value};
use review_model::{ModelSource, SourceReference, hash_hex};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::codes;
use crate::sources::{federation, source_position};

/// The identifier of the command.
pub const ID: &str = "arc_review.federation.refresh";
/// The chunk the content hash is streamed in, in bytes.
pub const HASH_CHUNK_BYTES: usize = 64 * 1024;
/// The Fluent message reported as progress while a refresh runs.
const PROGRESS: &str = "arc-review-cmd-refresh-progress";

/// Parameters of `arc_review.federation.refresh`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefreshParams {
    /// The sources to refresh; every source of the federation when absent.
    #[serde(default)]
    pub sources: Option<Vec<IdParam>>,
}

/// What `arc_review.federation.refresh` returns: the per-source refresh report.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RefreshResult {
    /// One entry per refreshed source, in federation order.
    pub sources: Vec<SourceRefresh>,
    /// The sources whose content changed; their new hash is recorded.
    pub changed: u64,
    /// The sources whose content hash already matched.
    pub unchanged: u64,
    /// The sources whose file could not be read; the recorded hash stays.
    pub missing: u64,
    /// The sources this refresh cannot read yet, Hub-referenced ones.
    pub skipped: u64,
    /// The revision the report was made against.
    pub revision: u64,
}

/// One source's part of the refresh report.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SourceRefresh {
    /// The source.
    pub source: IdParam,
    /// Its user-facing name.
    pub name: String,
    /// What the refresh found.
    pub status: RefreshStatus,
    /// The content hash the document records after the refresh, 64 lowercase hexadecimal
    /// characters; `null` for a source never read.
    pub content_hash: Option<String>,
}

/// What the refresh found for one source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefreshStatus {
    /// The file's content hash differs from the recorded one; the new hash is recorded.
    Changed,
    /// The file's content hash matches the recorded one.
    Unchanged,
    /// The file could not be opened or read; the recorded hash stays.
    Missing,
    /// The source is not readable as a local file in this refresh: Hub references.
    Skipped,
}

fn refresh(ctx: &mut Context<'_>, params: RefreshParams) -> Result<RefreshResult> {
    let (_, sources) = federation(ctx)?;
    let selected: Vec<ModelSource> = match params.sources {
        Some(ids) => ids
            .iter()
            .map(|IdParam(id)| -> Result<ModelSource> {
                let position = source_position(&sources, *id)?;
                sources.get(position).cloned().ok_or_else(|| {
                    Error::new(codes::SOURCE_UNKNOWN).with_detail("source", id.to_string())
                })
            })
            .collect::<Result<_>>()?,
        None => sources,
    };
    let total = selected.len();
    let mut report = RefreshResult {
        sources: Vec::new(),
        changed: 0,
        unchanged: 0,
        missing: 0,
        skipped: 0,
        revision: ctx.snapshot().revision(),
    };
    let mut updates: Vec<(ObjectId, [u8; 32])> = Vec::new();
    for (index, source) in selected.iter().enumerate() {
        ctx.progress(index as f64 / (total.max(1) as f64), PROGRESS);
        ctx.checkpoint()?;
        let recorded = source.content_hash.map(|hash| hash_hex(&hash));
        let (status, content_hash) = match &source.reference {
            SourceReference::Path(path) => match content_hash(ctx, path) {
                Ok(hash) if source.content_hash == Some(hash) => {
                    (RefreshStatus::Unchanged, recorded)
                }
                Ok(hash) => {
                    updates.push((source.id, hash));
                    (RefreshStatus::Changed, Some(hash_hex(&hash)))
                }
                Err(_) => (RefreshStatus::Missing, recorded),
            },
            SourceReference::HubVersion { .. } => (RefreshStatus::Skipped, recorded),
        };
        match status {
            RefreshStatus::Changed => report.changed += 1,
            RefreshStatus::Unchanged => report.unchanged += 1,
            RefreshStatus::Missing => report.missing += 1,
            RefreshStatus::Skipped => report.skipped += 1,
        }
        report.sources.push(SourceRefresh {
            source: IdParam(source.id),
            name: source.display_name.clone(),
            status,
            content_hash,
        });
    }
    // The document is changed only through the command's transaction: one undo step holds
    // every hash the refresh records.
    if !updates.is_empty() {
        let txn = ctx.txn()?;
        for (id, hash) in updates {
            txn.modify(
                id,
                FieldPath::new("content_hash"),
                Some(Value::String(hash_hex(&hash))),
            )?;
        }
    }
    Ok(report)
}

/// The BLAKE3 content hash of the file at `path`, streamed in chunks.
fn content_hash(ctx: &Context<'_>, path: &str) -> Result<[u8; 32]> {
    let file = ctx.open_read(std::path::Path::new(path)).map_err(|error| {
        Error::new(codes::REFRESH_FAILED)
            .with_detail("reason", error.code())
            .with_detail("path", path)
    })?;
    let mut hasher = blake3::Hasher::new();
    let mut chunk = vec![0_u8; HASH_CHUNK_BYTES];
    let mut reader = std::io::BufReader::new(file);
    loop {
        ctx.checkpoint()?;
        let read = std::io::Read::read(&mut reader, &mut chunk).map_err(|error| {
            Error::new(codes::REFRESH_FAILED)
                .with_detail("reason", "read")
                .with_detail("path", path)
                .with_detail("io", error.to_string())
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok(*hasher.finalize().as_bytes())
}

/// Registers `arc_review.federation.refresh`.
///
/// # Errors
///
/// `cmd.duplicate` when a command of this identifier is already registered.
pub fn register(registry: &mut Registry) -> Result<()> {
    registry.register(
        CommandSpec::new(
            ID,
            "arc-review-cmd-refresh-label",
            "arc-review-cmd-refresh-description",
            refresh,
        )
        .with_undo(UndoBehavior::Undoable)
        .with_permissions([Permission::Edit, Permission::FileRead]),
    )
}
