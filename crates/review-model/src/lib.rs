//! Review document and federation model foundations.

mod federation;
mod schema;

pub use federation::{
    DocumentMode, Federation, LengthUnit, ModelSource, Placement, PlacementError, ReviewDocument,
    SourceReference, SourceUnits,
};
pub use schema::{
    MAX_MODEL_SOURCES, MODEL_SOURCE_TYPE, REVIEW_DOCUMENT_TYPE, register_review_types,
    validate_model_source_fields,
};
