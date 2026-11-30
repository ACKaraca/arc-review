//! Review document and federation model foundations.

mod alignment;
mod codec;
mod federation;
mod schema;

pub use alignment::{AlignError, MAX_PAIRS, PointPair, RigidTransform, fit_rigid_transform};
pub use codec::{
    MODEL_SOURCE_CORRUPT, decode_placement, decode_reference, decode_source, document_values,
    hash_from_hex, hash_hex, model_sources, placement_value, reference_value, review_document,
    source_ids, source_list_value, source_values,
};
pub use federation::{
    DocumentMode, Federation, LengthUnit, ModelSource, Placement, PlacementError, ReviewDocument,
    SourceReference, SourceUnits, compose_rotation, rotate_by,
};
pub use schema::{
    MAX_MODEL_SOURCES, MODEL_SOURCE_TYPE, REVIEW_DOCUMENT_TYPE, document_field,
    register_review_types, source_field, validate_model_source_fields,
};
