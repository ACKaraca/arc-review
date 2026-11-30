//! The error codes owned by `review-commands`. The Fluent messages are in
//! `locales/en-US/arc-review.ftl` and `locales/tr-TR/arc-review.ftl`.

/// The error codes owned by `review-commands`.
pub mod codes {
    use arc_base::{Category, ErrorCode};

    /// The document already holds a review document root.
    pub const DOCUMENT_EXISTS: ErrorCode = ErrorCode {
        code: "arc_review.cmd.document_exists",
        category: Category::Conflict,
        message_id: "arc-review-cmd-document-exists",
    };
    /// The document holds no review document root.
    pub const NO_DOCUMENT: ErrorCode = ErrorCode {
        code: "arc_review.cmd.no_document",
        category: Category::NotFound,
        message_id: "arc-review-cmd-no-document",
    };
    /// No model source of the federation has the identifier given.
    pub const SOURCE_UNKNOWN: ErrorCode = ErrorCode {
        code: "arc_review.cmd.source_unknown",
        category: Category::NotFound,
        message_id: "arc-review-cmd-source-unknown",
    };
    /// A display name, path or Hub field is empty.
    pub const NAME_INVALID: ErrorCode = ErrorCode {
        code: "arc_review.cmd.name_invalid",
        category: Category::InvalidInput,
        message_id: "arc-review-cmd-name-invalid",
    };
    /// The reorder position is not a position of the federation.
    pub const POSITION_INVALID: ErrorCode = ErrorCode {
        code: "arc_review.cmd.position_invalid",
        category: Category::InvalidInput,
        message_id: "arc-review-cmd-position-invalid",
    };
    /// The point pairs cannot be fitted, or a parameter of the alignment is invalid: the
    /// detail `reason` names which.
    pub const ALIGN_INVALID: ErrorCode = ErrorCode {
        code: "arc_review.cmd.align_invalid",
        category: Category::InvalidInput,
        message_id: "arc-review-cmd-align-invalid",
    };
    /// The best fit of the point pairs leaves a residual beyond the tolerance given; the
    /// residuals are in the detail `residuals`.
    pub const ALIGN_TOLERANCE: ErrorCode = ErrorCode {
        code: "arc_review.cmd.align_tolerance",
        category: Category::InvalidInput,
        message_id: "arc-review-cmd-align-tolerance",
    };
    /// A source file could not be read during a refresh: the detail `reason` names the
    /// input or output error.
    pub const REFRESH_FAILED: ErrorCode = ErrorCode {
        code: "arc_review.cmd.refresh_failed",
        category: Category::Io,
        message_id: "arc-review-cmd-refresh-failed",
    };
    /// A model-source parameter is outside the range the command accepts.
    pub const PARAM_INVALID: ErrorCode = ErrorCode {
        code: "arc_review.cmd.param_invalid",
        category: Category::InvalidInput,
        message_id: "arc-review-cmd-param-invalid",
    };
}
