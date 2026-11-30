//! The storage codec between the federation types and `arc-doc` field values, and the queries
//! that read a stored review document. The registered schema (see [`crate::schema`]) fixes the
//! field order; the index constants there name it. Rows that do not match the schema fail with
//! [`MODEL_SOURCE_CORRUPT`] instead of being patched silently.

use arc_base::math::Point3;
use arc_base::{Category, Error, ErrorCode, ObjectId, Result};
use arc_doc::{Object, Snapshot, Value};

use crate::federation::{
    DocumentMode, LengthUnit, ModelSource, Placement, SourceReference, SourceUnits,
};
use crate::schema::{MODEL_SOURCE_TYPE, REVIEW_DOCUMENT_TYPE, document_field, source_field};

/// A stored model source row does not match the schema it declares.
pub const MODEL_SOURCE_CORRUPT: ErrorCode = ErrorCode {
    code: "arc_review.model_source.corrupt",
    category: Category::CorruptData,
    message_id: "arc-review-model-source-corrupt",
};

/// The hexadecimal digits of a content hash, in the order the schema stores them.
const HEX: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];
/// The tolerance a stored rotation's length may differ from one by; the schema validator at
/// commit uses the same.
const UNIT_EPSILON: f64 = 1e-12;

/// The field values of the model source `source`, in schema order. The scene cache key stays
/// absent until conversion fills it.
#[must_use]
pub fn source_values(source: &ModelSource) -> Vec<Option<Value>> {
    vec![
        Some(Value::String(source.display_name.clone())),
        Some(reference_value(&source.reference)),
        source
            .content_hash
            .map(|hash| Value::String(hash_hex(&hash))),
        source.units.declared.map(|unit| Value::Enum(unit.code())),
        Some(Value::Enum(source.units.assumed.code())),
        source
            .units
            .override_unit
            .map(|unit| Value::Enum(unit.code())),
        Some(Value::Bool(source.enabled)),
        None,
        Some(placement_value(&source.placement)),
    ]
}

/// The model source the stored object holds: the row's identifier with its decoded fields.
///
/// # Errors
///
/// [`MODEL_SOURCE_CORRUPT`] when any field does not match the schema: a wrong shape, an
/// unknown enum code, a rotation that is not a unit quaternion, or a content hash that is not
/// 64 lowercase hexadecimal characters.
pub fn decode_source(object: &Object) -> Result<ModelSource> {
    let values = &object.values;
    let display_name = string_at(values, source_field::DISPLAY_NAME)?;
    let reference = decode_reference(record_at(values, source_field::SOURCE_REFERENCE)?)?;
    let content_hash = match value_at(values, source_field::CONTENT_HASH)? {
        Some(Value::String(hash)) => {
            let bytes =
                hash_from_hex(hash).ok_or_else(|| corrupt("content_hash is not hexadecimal"))?;
            Some(bytes)
        }
        None => None,
        Some(_) => return Err(corrupt("content_hash is not a string")),
    };
    let declared = optional_unit(values, source_field::DECLARED_UNIT)?;
    let assumed = required_unit(values, source_field::ASSUMED_UNIT)?;
    let override_unit = optional_unit(values, source_field::UNIT_OVERRIDE)?;
    let enabled = match value_at(values, source_field::ENABLED)? {
        Some(Value::Bool(enabled)) => *enabled,
        _ => return Err(corrupt("enabled is not a boolean")),
    };
    let placement = decode_placement(record_at(values, source_field::PLACEMENT)?)?;
    if object.values.len() != 9 {
        return Err(corrupt("the row has the wrong number of fields"));
    }
    Ok(ModelSource {
        id: object.id,
        display_name,
        reference,
        content_hash,
        units: SourceUnits {
            declared,
            assumed,
            override_unit,
        },
        enabled,
        placement,
    })
}

/// The field values of a new review document root: title, mode, an empty source list, the
/// project base point, the coordinate reference system and the display unit, in schema order.
#[must_use]
pub fn document_values(
    title: &str,
    mode: DocumentMode,
    project_base_point: [f64; 3],
    project_crs: Option<&str>,
    display_unit: LengthUnit,
) -> Vec<Option<Value>> {
    vec![
        Some(Value::String(title.to_owned())),
        Some(Value::Enum(mode.code())),
        Some(source_list_value(&[])),
        Some(Value::Point3(Point3::new(
            project_base_point[0],
            project_base_point[1],
            project_base_point[2],
        ))),
        project_crs.map(|crs| Value::String(crs.to_owned())),
        Some(Value::Enum(display_unit.code())),
    ]
}

/// The reference list value of the source identifiers `ids`, in order.
#[must_use]
pub fn source_list_value(ids: &[ObjectId]) -> Value {
    Value::List(ids.iter().copied().map(Value::Reference).collect())
}

/// The review document root of `snapshot`; `None` while no review document was created.
#[must_use]
pub fn review_document(snapshot: &Snapshot) -> Option<ObjectId> {
    snapshot
        .iter_type(REVIEW_DOCUMENT_TYPE)
        .ok()?
        .map(|(_, object)| object.id)
        .min()
}

/// The identifiers of the root's model sources, in federation order.
///
/// # Errors
///
/// [`MODEL_SOURCE_CORRUPT`] when the source list holds a value that is not a reference.
pub fn source_ids(snapshot: &Snapshot, root: ObjectId) -> Result<Vec<ObjectId>> {
    let handle = snapshot.resolve(root)?;
    let object = snapshot.get(handle)?;
    let Some(list) = object.values.get(document_field::MODEL_SOURCES) else {
        return Ok(Vec::new());
    };
    let Some(Value::List(entries)) = list else {
        return Err(corrupt("model_sources is not a list"));
    };
    entries
        .iter()
        .map(|entry| match entry {
            Value::Reference(id) => Ok(*id),
            _ => Err(corrupt(
                "model_sources holds a value that is not a reference",
            )),
        })
        .collect()
}

/// The root's model sources, decoded, in federation order.
///
/// # Errors
///
/// Those of [`source_ids`] and [`decode_source`]; an object the list names that is not a model
/// source fails with [`MODEL_SOURCE_CORRUPT`].
pub fn model_sources(snapshot: &Snapshot, root: ObjectId) -> Result<Vec<ModelSource>> {
    source_ids(snapshot, root)?
        .into_iter()
        .map(|id| {
            let handle = snapshot.resolve(id)?;
            let key = snapshot
                .type_key(handle)
                .map(|key| key.as_str().to_owned())
                .ok_or_else(|| corrupt("the referenced object has no type"))?;
            if key != MODEL_SOURCE_TYPE {
                return Err(corrupt("model_sources names an object of another type"));
            }
            let object = snapshot.get(handle)?;
            decode_source(object)
        })
        .collect()
}

/// The source reference record value of `reference`.
#[must_use]
pub fn reference_value(reference: &SourceReference) -> Value {
    let (kind, path, project, file, version) = match reference {
        SourceReference::Path(path) => (0_u32, Some(path.clone()), None, None, None),
        SourceReference::HubVersion {
            project,
            file,
            version,
        } => (
            1_u32,
            None,
            Some(project.clone()),
            Some(file.clone()),
            Some(version.clone()),
        ),
    };
    Value::Record(vec![
        Some(Value::Enum(kind)),
        path.map(Value::String),
        project.map(Value::String),
        file.map(Value::String),
        version.map(Value::String),
    ])
}

/// The source reference the stored record holds.
///
/// # Errors
///
/// [`MODEL_SOURCE_CORRUPT`] when the record does not match its kind: a missing path, hub
/// fields of the wrong kind, or an empty field.
pub fn decode_reference(record: &[Option<Value>]) -> Result<SourceReference> {
    if record.len() != 5 {
        return Err(corrupt("source_reference has the wrong shape"));
    }
    let kind = match record.first().and_then(|value| value.as_ref()) {
        Some(Value::Enum(kind)) => *kind,
        _ => return Err(corrupt("source_reference has no kind")),
    };
    let field = |index: usize| -> Result<Option<String>> {
        match record.get(index).and_then(|value| value.as_ref()) {
            None => Ok(None),
            Some(Value::String(text)) if !text.is_empty() => Ok(Some(text.clone())),
            Some(Value::String(_)) => Err(corrupt("a source reference field is empty")),
            Some(_) => Err(corrupt("a source reference field is not a string")),
        }
    };
    match kind {
        0 => {
            let path = field(1)?;
            let hub = [field(2)?, field(3)?, field(4)?];
            if hub.iter().any(Option::is_some) {
                return Err(corrupt("a path reference names Hub fields"));
            }
            path.map(SourceReference::Path)
                .ok_or_else(|| corrupt("a path reference has no path"))
        }
        1 => {
            let path = field(1)?;
            let project = field(2)?;
            let file = field(3)?;
            let version = field(4)?;
            if path.is_some() {
                return Err(corrupt("a Hub reference names a path"));
            }
            match (project, file, version) {
                (Some(project), Some(file), Some(version)) => Ok(SourceReference::HubVersion {
                    project,
                    file,
                    version,
                }),
                _ => Err(corrupt("a Hub reference is missing a field")),
            }
        }
        _ => Err(corrupt("source_reference has an unknown kind")),
    }
}

/// The placement record value of `placement`: translation, rotation and scale.
#[must_use]
pub fn placement_value(placement: &Placement) -> Value {
    let translation = placement.translation();
    let rotation = placement.rotation();
    Value::Record(vec![
        Some(Value::Point3(Point3::new(
            translation[0],
            translation[1],
            translation[2],
        ))),
        Some(Value::Record(
            rotation
                .into_iter()
                .map(|component| Some(Value::F64(component)))
                .collect(),
        )),
        Some(Value::F64(placement.scale())),
    ])
}

/// The placement the stored record holds; a rotation that is not a unit quaternion is damaged,
/// exactly as the schema validator at commit refuses it.
///
/// # Errors
///
/// [`MODEL_SOURCE_CORRUPT`] when the record has the wrong shape or holds values the placement
/// refuses: a non-finite coordinate or a rotation whose length is not one.
pub fn decode_placement(record: &[Option<Value>]) -> Result<Placement> {
    if record.len() != 3 {
        return Err(corrupt("placement has the wrong shape"));
    }
    let translation = match record.first().and_then(|value| value.as_ref()) {
        Some(Value::Point3(point)) => [point.x, point.y, point.z],
        _ => return Err(corrupt("placement has no translation")),
    };
    let rotation = match record.get(1).and_then(|value| value.as_ref()) {
        Some(Value::Record(components)) => {
            if components.len() != 4 {
                return Err(corrupt("placement rotation has the wrong shape"));
            }
            let mut rotation = [0.0_f64; 4];
            for (slot, component) in rotation.iter_mut().zip(components) {
                match component.as_ref() {
                    Some(Value::F64(value)) => *slot = *value,
                    _ => return Err(corrupt("placement rotation has a non-number component")),
                }
            }
            rotation
        }
        _ => return Err(corrupt("placement has no rotation")),
    };
    let scale = match record.get(2).and_then(|value| value.as_ref()) {
        Some(Value::F64(scale)) => *scale,
        _ => return Err(corrupt("placement has no scale")),
    };
    let length = rotation
        .iter()
        .fold(0.0_f64, |acc, value| acc.hypot(*value));
    if !length.is_finite() || (length - 1.0).abs() > UNIT_EPSILON {
        return Err(corrupt("placement rotation is not a unit quaternion"));
    }
    Placement::new(translation, rotation, scale)
        .map_err(|_| corrupt("placement holds values the placement refuses"))
}

/// The 64 lowercase hexadecimal characters of the content hash `hash`.
#[must_use]
pub fn hash_hex(hash: &[u8; 32]) -> String {
    let mut text = String::with_capacity(64);
    for byte in hash {
        text.push(HEX[(byte >> 4) as usize]);
        text.push(HEX[(byte & 0x0f) as usize]);
    }
    text
}

/// The content hash of 64 lowercase hexadecimal characters; `None` for any other text.
#[must_use]
pub fn hash_from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let digit = |byte: u8| -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    };
    let mut hash = [0_u8; 32];
    for (slot, pair) in hash.iter_mut().zip(text.as_bytes().chunks(2)) {
        *slot = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    Some(hash)
}

/// The required field at `index`, or `None` when it is absent; a damaged row is refused.
fn value_at(values: &[Option<Value>], index: usize) -> Result<&Option<Value>> {
    values
        .get(index)
        .ok_or_else(|| corrupt("the row has fewer fields than the schema declares"))
}

/// The record at `index`.
fn record_at(values: &[Option<Value>], index: usize) -> Result<&[Option<Value>]> {
    match value_at(values, index)?.as_ref() {
        Some(Value::Record(record)) => Ok(record),
        _ => Err(corrupt("the field is not a record")),
    }
}

/// The string at `index`.
fn string_at(values: &[Option<Value>], index: usize) -> Result<String> {
    match value_at(values, index)?.as_ref() {
        Some(Value::String(text)) if !text.is_empty() => Ok(text.clone()),
        Some(Value::String(_)) => Err(corrupt("the string field is empty")),
        _ => Err(corrupt("the field is not a string")),
    }
}

/// The optional unit at `index`.
fn optional_unit(values: &[Option<Value>], index: usize) -> Result<Option<LengthUnit>> {
    match value_at(values, index)?.as_ref() {
        None => Ok(None),
        Some(Value::Enum(code)) => LengthUnit::from_code(*code)
            .map(Some)
            .ok_or_else(|| corrupt("the unit code is unknown")),
        Some(_) => Err(corrupt("the unit field is not an enum")),
    }
}

/// The required unit at `index`.
fn required_unit(values: &[Option<Value>], index: usize) -> Result<LengthUnit> {
    match value_at(values, index)?.as_ref() {
        Some(Value::Enum(code)) => {
            LengthUnit::from_code(*code).ok_or_else(|| corrupt("the unit code is unknown"))
        }
        _ => Err(corrupt("the unit field is not an enum")),
    }
}

/// The corrupt-row error with `reason`.
fn corrupt(reason: &'static str) -> Error {
    Error::new(MODEL_SOURCE_CORRUPT).with_detail("reason", reason)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        reason = "test code asserts on checked values"
    )]

    use super::*;
    use arc_base::id::Identifier;

    fn source(id: ObjectId) -> ModelSource {
        ModelSource {
            id,
            display_name: "Site model".to_owned(),
            reference: SourceReference::Path("site.ifc".to_owned()),
            content_hash: Some([0xab; 32]),
            units: SourceUnits {
                declared: Some(LengthUnit::Millimetre),
                assumed: LengthUnit::Metre,
                override_unit: None,
            },
            enabled: true,
            placement: Placement::new([1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0], 0.5).unwrap(),
        }
    }

    #[test]
    fn source_rows_round_trip_through_the_storage_values() {
        let expected = source(ObjectId::from_u128(7));
        let object = Object::new(
            expected.id,
            arc_doc::SchemaVersion::new(1, 0),
            arc_doc::Header::default(),
            source_values(&expected),
        );

        assert_eq!(decode_source(&object).ok(), Some(expected));
    }

    #[test]
    fn hub_references_round_trip_and_keep_their_fields() {
        let expected = ModelSource {
            id: ObjectId::from_u128(1),
            display_name: "Hub model".to_owned(),
            reference: SourceReference::HubVersion {
                project: "project".to_owned(),
                file: "file".to_owned(),
                version: "version".to_owned(),
            },
            content_hash: None,
            units: SourceUnits {
                declared: None,
                assumed: LengthUnit::Foot,
                override_unit: Some(LengthUnit::Metre),
            },
            enabled: false,
            placement: Placement::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], 0.3048).unwrap(),
        };
        let object = Object::new(
            expected.id,
            arc_doc::SchemaVersion::new(1, 0),
            arc_doc::Header::default(),
            source_values(&expected),
        );

        assert_eq!(decode_source(&object).ok(), Some(expected));
    }

    #[test]
    fn damaged_rows_are_refused_not_repaired() {
        // An empty display name.
        let mut values = source_values(&source(ObjectId::from_u128(7)));
        values[source_field::DISPLAY_NAME] = Some(Value::String(String::new()));
        let object = stored_object(values);
        assert!(decode_source(&object).is_err());

        // A rotation that is not a unit quaternion.
        let mut values = source_values(&source(ObjectId::from_u128(7)));
        double_rotation(&mut values);
        let object = stored_object(values);
        assert!(decode_source(&object).is_err());

        // An unknown unit code.
        let mut values = source_values(&source(ObjectId::from_u128(7)));
        values[source_field::ASSUMED_UNIT] = Some(Value::Enum(9));
        let object = stored_object(values);
        assert!(decode_source(&object).is_err());
    }

    /// A stored object with the field values of a model source.
    fn stored_object(values: Vec<Option<Value>>) -> Object {
        Object::new(
            ObjectId::from_u128(7),
            arc_doc::SchemaVersion::new(1, 0),
            arc_doc::Header::default(),
            values,
        )
    }

    /// Doubles every component of the stored rotation.
    fn double_rotation(values: &mut [Option<Value>]) {
        let Some(field) = values.get_mut(source_field::PLACEMENT) else {
            return;
        };
        let Some(Value::Record(placement)) = field else {
            return;
        };
        let Some(rotation) = placement.get_mut(1) else {
            return;
        };
        let Some(Value::Record(components)) = rotation else {
            return;
        };
        for component in components.iter_mut() {
            if let Some(Value::F64(value)) = component {
                *value *= 2.0;
            }
        }
    }

    #[test]
    fn content_hashes_round_trip_between_bytes_and_hexadecimal() {
        let mut full = [0_u8; 32];
        full[..8].copy_from_slice(&[0x00, 0x01, 0xfe, 0xff, 0x0a, 0x0f, 0xa5, 0x5a]);
        let text = hash_hex(&full);
        assert_eq!(text.len(), 64);
        assert_eq!(hash_from_hex(&text), Some(full));
        assert_eq!(hash_from_hex("00"), None);
        assert_eq!(hash_from_hex(&"0".repeat(63)), None);
        assert_eq!(hash_from_hex(&"g".repeat(64)), None);
        assert_eq!(hash_from_hex(&format!("{}G", "0".repeat(63))), None);
    }

    #[test]
    fn references_refuse_records_that_do_not_match_their_kind() {
        // A path reference with Hub fields is damaged.
        let record = vec![
            Some(Value::Enum(0)),
            Some(Value::String("model.ifc".to_owned())),
            Some(Value::String("project".to_owned())),
            None,
            None,
        ];
        assert!(decode_reference(&record).is_err());

        // An empty path is damaged.
        let record = vec![
            Some(Value::Enum(0)),
            Some(Value::String(String::new())),
            None,
            None,
            None,
        ];
        assert!(decode_reference(&record).is_err());

        // Hub references need all three fields.
        let hub = vec![
            Some(Value::Enum(1)),
            None,
            Some(Value::String("project".to_owned())),
            None,
            Some(Value::String("version".to_owned())),
        ];
        assert!(decode_reference(&hub).is_err());

        let valid = vec![
            Some(Value::Enum(0)),
            Some(Value::String("model.ifc".to_owned())),
            None,
            None,
            None,
        ];
        assert_eq!(
            decode_reference(&valid).ok(),
            Some(SourceReference::Path("model.ifc".to_owned()))
        );
    }

    #[test]
    fn placements_round_trip_and_refuse_damaged_rows() {
        let placement = Placement::new([1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0], 0.001).unwrap();
        let Value::Record(record) = placement_value(&placement) else {
            panic!("a placement encodes as a record");
        };
        assert_eq!(decode_placement(&record).ok(), Some(placement));

        // A stored rotation of twice unit length is damaged.
        let mut damaged = record.clone();
        let Some(field) = damaged.get_mut(1) else {
            panic!("the rotation is present");
        };
        let Some(Value::Record(components)) = field else {
            panic!("the rotation is a record");
        };
        for component in components.iter_mut() {
            if let Some(Value::F64(value)) = component {
                *value *= 2.0;
            }
        }
        assert!(decode_placement(&damaged).is_err());
        assert!(decode_placement(&[]).is_err());
    }
}
