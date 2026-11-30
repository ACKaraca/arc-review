use arc_base::{Category, Error, ErrorCode, Result};
use arc_doc::{
    Bound, Cardinality, EnumVariant, FieldDecl, Finding, OnCopy, OnDelete, ReferenceSpec,
    RelationshipRule, Schema, SchemaVersion, Severity, Strength, TypeDecl, TypeKey, TypeRegistry,
    Value, ValueType,
};

/// Maximum model sources in one review document.
pub const MAX_MODEL_SOURCES: u32 = 100_000;
/// Registered type key for the document root.
pub const REVIEW_DOCUMENT_TYPE: &str = "arc_review.review_document";
/// Registered type key for a model source.
pub const MODEL_SOURCE_TYPE: &str = "arc_review.model_source";

/// The field indices of the model source type, in declared order.
pub mod source_field {
    /// The user-facing source name.
    pub const DISPLAY_NAME: usize = 0;
    /// The external location record.
    pub const SOURCE_REFERENCE: usize = 1;
    /// The content hash, 64 lowercase hexadecimal characters.
    pub const CONTENT_HASH: usize = 2;
    /// The unit the source declares, when it declares one.
    pub const DECLARED_UNIT: usize = 3;
    /// The unit used when the source declares none.
    pub const ASSUMED_UNIT: usize = 4;
    /// The review-side unit override, when one is set.
    pub const UNIT_OVERRIDE: usize = 5;
    /// Whether the source is loaded and shown.
    pub const ENABLED: usize = 6;
    /// The scene cache key, once conversion has produced a cache.
    pub const SCENE_CACHE_KEY: usize = 7;
    /// The review-side placement record.
    pub const PLACEMENT: usize = 8;
}

/// The field indices of the review document type, in declared order.
pub mod document_field {
    /// The document title.
    pub const TITLE: usize = 0;
    /// The linked or packaged storage mode.
    pub const MODE: usize = 1;
    /// The ordered model source references.
    pub const MODEL_SOURCES: usize = 2;
    /// The project base point.
    pub const PROJECT_BASE_POINT: usize = 3;
    /// The coordinate reference system identifier, when known.
    pub const PROJECT_CRS: usize = 4;
    /// The unit federation coordinates are shown in.
    pub const DISPLAY_UNIT: usize = 5;
}

const MODEL_SOURCE_INVALID: ErrorCode = ErrorCode {
    code: "arc_review.model_source.invalid",
    category: Category::InvalidInput,
    message_id: "arc-review-model-source-invalid",
};

/// Registers the initial review document and model source schemas.
pub fn register_review_types(registry: &mut TypeRegistry) -> Result<()> {
    registry.register(model_source_decl()?)?;
    registry.register(review_document_decl()?)?;
    Ok(())
}

fn model_source_decl() -> Result<TypeDecl> {
    let placement = FieldDecl::new(
        "placement",
        ValueType::Record(vec![
            FieldDecl::new("translation", ValueType::Point3),
            FieldDecl::new(
                "rotation",
                ValueType::Record(vec![
                    FieldDecl::new("x", ValueType::F64),
                    FieldDecl::new("y", ValueType::F64),
                    FieldDecl::new("z", ValueType::F64),
                    FieldDecl::new("w", ValueType::F64),
                ]),
            ),
            FieldDecl::new("scale", ValueType::F64).with_bound(Bound::Real {
                min: f64::MIN_POSITIVE,
                max: f64::MAX,
            }),
        ]),
    );
    let fields = vec![
        FieldDecl::new("display_name", ValueType::String),
        FieldDecl::new(
            "source_reference",
            ValueType::Record(vec![
                FieldDecl::new(
                    "kind",
                    ValueType::Enum(vec![
                        EnumVariant::new("path", 0),
                        EnumVariant::new("hub_version", 1),
                    ]),
                ),
                FieldDecl::new("path", ValueType::String).optional(),
                FieldDecl::new("hub_project", ValueType::String).optional(),
                FieldDecl::new("hub_file", ValueType::String).optional(),
                FieldDecl::new("hub_version", ValueType::String).optional(),
            ]),
        ),
        FieldDecl::new("content_hash", ValueType::String).optional(),
        FieldDecl::new("declared_unit", length_unit_type()).optional(),
        FieldDecl::new("assumed_unit", length_unit_type()),
        FieldDecl::new("unit_override", length_unit_type()).optional(),
        FieldDecl::new("enabled", ValueType::Bool).with_default(Value::Bool(true)),
        FieldDecl::new("scene_cache_key", ValueType::String).optional(),
        placement,
    ];
    let mut declaration = TypeDecl::new(
        TypeKey::new(MODEL_SOURCE_TYPE)?,
        Schema::new(SchemaVersion::new(1, 0), fields),
    );
    declaration.validators.push(validate_model_source_fields);
    Ok(declaration)
}

fn review_document_decl() -> Result<TypeDecl> {
    let source_type = TypeKey::new(MODEL_SOURCE_TYPE)?;
    let sources = ValueType::List(Box::new(ValueType::Reference(ReferenceSpec {
        targets: vec![source_type],
        rule: RelationshipRule {
            strength: Strength::Owning,
            on_delete: OnDelete::Cascade,
            on_copy: OnCopy::CopyTarget,
            cardinality: Cardinality::Many {
                max: MAX_MODEL_SOURCES,
            },
        },
    })));
    let fields = vec![
        FieldDecl::new("title", ValueType::String),
        FieldDecl::new(
            "mode",
            ValueType::Enum(vec![
                EnumVariant::new("linked", 0),
                EnumVariant::new("packaged", 1),
            ]),
        )
        .with_default(Value::Enum(0)),
        FieldDecl::new("model_sources", sources),
        FieldDecl::new("project_base_point", ValueType::Point3),
        FieldDecl::new("project_crs", ValueType::String).optional(),
        FieldDecl::new("display_unit", length_unit_type()).with_default(Value::Enum(0)),
    ];
    Ok(TypeDecl::new(
        TypeKey::new(REVIEW_DOCUMENT_TYPE)?,
        Schema::new(SchemaVersion::new(1, 0), fields),
    ))
}

fn length_unit_type() -> ValueType {
    ValueType::Enum(vec![
        EnumVariant::new("metre", 0),
        EnumVariant::new("millimetre", 1),
        EnumVariant::new("centimetre", 2),
        EnumVariant::new("kilometre", 3),
        EnumVariant::new("foot", 4),
        EnumVariant::new("inch", 5),
    ])
}

/// Checks model-source invariants that span fields.
///
/// The registered type runs this at transaction commit. Loaders should also call it when
/// accepting stored source records.
pub fn validate_model_source_fields(values: &[Option<Value>]) -> Vec<Finding> {
    use source_field as field;
    if let Some(hash) = values.get(field::CONTENT_HASH).and_then(value) {
        let valid_hash = match hash {
            Value::String(hash) => {
                hash.len() == 64
                    && hash
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            }
            _ => false,
        };
        if !valid_hash {
            return invalid_model_source(
                "content_hash must be 64 lowercase hexadecimal characters",
            );
        }
    }

    let Some(Value::Record(reference)) =
        values.get(field::SOURCE_REFERENCE).and_then(Option::as_ref)
    else {
        return invalid_model_source("source_reference is not a record");
    };
    if reference.len() != 5 {
        return invalid_model_source("source_reference has an invalid shape");
    }

    let kind = reference
        .first()
        .and_then(value)
        .and_then(|value| match value {
            Value::Enum(kind) => Some(*kind),
            _ => None,
        });
    let path = reference.get(1).and_then(value).and_then(non_empty_string);
    let hub_fields = [2, 3, 4].map(|index| {
        reference
            .get(index)
            .and_then(value)
            .and_then(non_empty_string)
    });
    let reference_is_valid = match kind {
        Some(0) => path.is_some() && hub_fields.iter().all(Option::is_none),
        Some(1) => path.is_none() && hub_fields.iter().all(Option::is_some),
        _ => false,
    };
    if !reference_is_valid {
        return invalid_model_source("source_reference fields do not match its kind");
    }

    let Some(Value::Record(placement)) = values.get(field::PLACEMENT).and_then(Option::as_ref)
    else {
        return invalid_model_source("placement is not a record");
    };
    let Some(Value::Record(rotation)) = placement.get(1).and_then(value) else {
        return invalid_model_source("rotation is not a record");
    };
    let components = [0, 1, 2, 3].map(|index| {
        rotation
            .get(index)
            .and_then(value)
            .and_then(|value| match value {
                Value::F64(component) => Some(*component),
                _ => None,
            })
    });
    let [Some(x), Some(y), Some(z), Some(w)] = components else {
        return invalid_model_source("rotation has invalid components");
    };
    let length = x.hypot(y).hypot(z).hypot(w);
    if !length.is_finite() || (length - 1.0).abs() > 1e-12 {
        return invalid_model_source("rotation must be a unit quaternion");
    }
    Vec::new()
}

fn value(field: &Option<Value>) -> Option<&Value> {
    field.as_ref()
}

fn non_empty_string(value: &Value) -> Option<&str> {
    match value {
        Value::String(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn invalid_model_source(reason: &'static str) -> Vec<Finding> {
    vec![Finding {
        severity: Severity::Error,
        error: Error::new(MODEL_SOURCE_INVALID).with_detail("reason", reason),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_document_and_source_schemas() -> Result<()> {
        let mut registry = TypeRegistry::new();
        register_review_types(&mut registry)?;

        assert!(registry.get(REVIEW_DOCUMENT_TYPE).is_some());
        assert!(registry.get(MODEL_SOURCE_TYPE).is_some());
        Ok(())
    }

    #[test]
    fn rejects_source_references_with_missing_or_conflicting_fields() {
        let values = model_source_values(
            vec![
                Some(Value::Enum(0)),
                None,
                Some(Value::String("project".to_owned())),
                Some(Value::String("file".to_owned())),
                Some(Value::String("version".to_owned())),
            ],
            [0.0, 0.0, 0.0, 1.0],
        );

        assert_eq!(
            validate_model_source_fields(&values)
                .first()
                .map(|finding| finding.error.code()),
            Some(MODEL_SOURCE_INVALID.code)
        );
    }

    #[test]
    fn rejects_non_unit_rotation_in_stored_source() {
        let values = model_source_values(
            vec![
                Some(Value::Enum(0)),
                Some(Value::String("model.ifc".to_owned())),
                None,
                None,
                None,
            ],
            [0.0, 0.0, 0.0, 2.0],
        );

        assert_eq!(
            validate_model_source_fields(&values)
                .first()
                .map(|finding| finding.error.code()),
            Some(MODEL_SOURCE_INVALID.code)
        );
    }

    #[test]
    fn accepts_complete_path_reference_and_unit_rotation() {
        let values = model_source_values(
            vec![
                Some(Value::Enum(0)),
                Some(Value::String("model.ifc".to_owned())),
                None,
                None,
                None,
            ],
            [0.0, 0.0, 0.0, 1.0],
        );

        assert!(validate_model_source_fields(&values).is_empty());
    }

    fn model_source_values(
        reference: Vec<Option<Value>>,
        rotation: [f64; 4],
    ) -> Vec<Option<Value>> {
        let mut values = vec![None; 9];
        values[1] = Some(Value::Record(reference));
        values[8] = Some(Value::Record(vec![
            None,
            Some(Value::Record(
                rotation
                    .into_iter()
                    .map(|component| Some(Value::F64(component)))
                    .collect(),
            )),
            None,
        ]));
        values
    }
}
