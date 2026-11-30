use arc_base::ObjectId;

/// Whether scene caches are linked from outside the document or embedded in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentMode {
    /// Store source references and review data without scene caches.
    Linked,
    /// Embed scene caches for enabled sources.
    Packaged,
}

/// A length unit used to interpret source coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthUnit {
    /// Metres.
    Metre,
    /// Millimetres.
    Millimetre,
    /// Centimetres.
    Centimetre,
    /// Kilometres.
    Kilometre,
    /// International feet.
    Foot,
    /// International inches.
    Inch,
}

impl LengthUnit {
    /// The number of metres represented by one unit.
    #[must_use]
    pub const fn metres_per_unit(self) -> f64 {
        match self {
            Self::Metre => 1.0,
            Self::Millimetre => 0.001,
            Self::Centimetre => 0.01,
            Self::Kilometre => 1_000.0,
            Self::Foot => 0.3048,
            Self::Inch => 0.0254,
        }
    }
}

/// The unit information retained for a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceUnits {
    /// The unit declared by the source, if any.
    pub declared: Option<LengthUnit>,
    /// The configured unit used when the source has no declared unit.
    pub assumed: LengthUnit,
    /// An explicit review-side override, if set.
    pub override_unit: Option<LengthUnit>,
}

impl SourceUnits {
    /// The unit used to interpret this source.
    #[must_use]
    pub const fn effective(self) -> LengthUnit {
        match self.override_unit {
            Some(unit) => unit,
            None => match self.declared {
                Some(unit) => unit,
                None => self.assumed,
            },
        }
    }
}

/// A model source's external location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceReference {
    /// A filesystem path, stored as a string so the document controls path resolution.
    Path(String),
    /// A pinned version in Arc Hub.
    HubVersion {
        /// The Hub project identifier.
        project: String,
        /// The file identifier.
        file: String,
        /// The immutable version identifier.
        version: String,
    },
}

/// A positive uniform scale, rotation and translation applied to source coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Translation in project coordinates.
    translation: [f64; 3],
    /// Unit quaternion in x, y, z, w order.
    rotation: [f64; 4],
    /// Positive uniform scale.
    scale: f64,
}

impl Placement {
    /// Creates a placement and normalizes its quaternion.
    ///
    /// Returns an error when the translation or rotation contains a non-finite value, the
    /// quaternion has zero length, or the scale is not finite and positive.
    pub fn new(
        translation: [f64; 3],
        rotation: [f64; 4],
        scale: f64,
    ) -> Result<Self, PlacementError> {
        if !translation.into_iter().all(f64::is_finite) {
            return Err(PlacementError::NonFiniteTranslation);
        }
        if !scale.is_finite() || scale <= 0.0 {
            return Err(PlacementError::InvalidScale);
        }
        if !rotation.into_iter().all(f64::is_finite) {
            return Err(PlacementError::NonFiniteRotation);
        }
        let length = rotation[0]
            .hypot(rotation[1])
            .hypot(rotation[2])
            .hypot(rotation[3]);
        if !length.is_finite() || length == 0.0 {
            return Err(PlacementError::InvalidRotation);
        }
        Ok(Self {
            translation,
            rotation: rotation.map(|value| value / length),
            scale,
        })
    }

    /// The translation in project coordinates.
    #[must_use]
    pub const fn translation(self) -> [f64; 3] {
        self.translation
    }

    /// The normalized unit quaternion in x, y, z, w order.
    #[must_use]
    pub const fn rotation(self) -> [f64; 4] {
        self.rotation
    }

    /// The positive uniform scale.
    #[must_use]
    pub const fn scale(self) -> f64 {
        self.scale
    }
}

/// A placement validation failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementError {
    /// Translation contains a non-finite coordinate.
    NonFiniteTranslation,
    /// Rotation contains a non-finite component.
    NonFiniteRotation,
    /// Rotation quaternion has zero or unrepresentable length.
    InvalidRotation,
    /// Scale is not finite and positive.
    InvalidScale,
}

/// One independently refreshable source in a federation.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelSource {
    /// Stable source identity, used as the first part of every item key.
    pub id: ObjectId,
    /// User-facing source name.
    pub display_name: String,
    /// External source location.
    pub reference: SourceReference,
    /// BLAKE3 digest of the source content, when it has been read.
    pub content_hash: Option<[u8; 32]>,
    /// Source and override unit information.
    pub units: SourceUnits,
    /// Whether this source is currently loaded and visible.
    pub enabled: bool,
    /// Review-side placement; the source itself remains unchanged.
    pub placement: Placement,
}

/// The ordered model sources and shared project coordinate settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Federation {
    /// Sources in model-tree order.
    pub sources: Vec<ModelSource>,
    /// Project base point in project coordinates.
    pub project_base_point: [f64; 3],
    /// Coordinate reference system identifier, if known.
    pub project_crs: Option<String>,
    /// Unit used to display federation coordinates.
    pub display_unit: LengthUnit,
}

/// The review document's federation root and storage mode.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewDocument {
    /// Document title.
    pub title: String,
    /// Linked or packaged storage mode.
    pub mode: DocumentMode,
    /// Ordered sources and project coordinate settings.
    pub federation: Federation,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_normalizes_rotation_and_preserves_uniform_scale() {
        assert_eq!(
            Placement::new([1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 2.0], 0.5),
            Ok(Placement {
                translation: [1.0, 2.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: 0.5,
            })
        );
    }

    #[test]
    fn placement_rejects_non_finite_coordinates_and_non_positive_scale() {
        assert_eq!(
            Placement::new([f64::NAN, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], 1.0),
            Err(PlacementError::NonFiniteTranslation)
        );
        assert_eq!(
            Placement::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], 0.0),
            Err(PlacementError::InvalidScale)
        );
        assert_eq!(
            Placement::new([0.0; 3], [0.0; 4], 1.0),
            Err(PlacementError::InvalidRotation)
        );
    }

    #[test]
    fn explicit_unit_override_takes_precedence() {
        let units = SourceUnits {
            declared: Some(LengthUnit::Millimetre),
            assumed: LengthUnit::Foot,
            override_unit: Some(LengthUnit::Metre),
        };

        assert_eq!(units.effective(), LengthUnit::Metre);
        assert_eq!(LengthUnit::Millimetre.metres_per_unit(), 0.001);
    }
}
