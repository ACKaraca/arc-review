use arc_base::ObjectId;

/// Whether scene caches are linked from outside the document or embedded in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentMode {
    /// Store source references and review data without scene caches.
    Linked,
    /// Embed scene caches for enabled sources.
    Packaged,
}

impl DocumentMode {
    /// The storage code of the mode in the document schema, in the order the schema declares
    /// the variants.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::Linked => 0,
            Self::Packaged => 1,
        }
    }

    /// The mode a storage code names; `None` for a code the schema does not declare.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Linked),
            1 => Some(Self::Packaged),
            _ => None,
        }
    }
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

    /// The storage code of the unit in the enum fields of the document schema, in the order the
    /// schema declares the variants.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::Metre => 0,
            Self::Millimetre => 1,
            Self::Centimetre => 2,
            Self::Kilometre => 3,
            Self::Foot => 4,
            Self::Inch => 5,
        }
    }

    /// The unit a storage code names; `None` for a code the schema does not declare.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Metre),
            1 => Some(Self::Millimetre),
            2 => Some(Self::Centimetre),
            3 => Some(Self::Kilometre),
            4 => Some(Self::Foot),
            5 => Some(Self::Inch),
            _ => None,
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

    /// The placement's image of a point of the source, in source units: the point rotated by
    /// the placement's quaternion around its origin, moved by its translation, with the source
    /// unit scale applied. Project coordinates are in metres.
    #[must_use]
    pub fn transform_point(self, point: [f64; 3]) -> [f64; 3] {
        let scaled = point.map(|value| value * self.scale);
        let rotated = rotate_by(self.rotation, scaled);
        [
            rotated[0] + self.translation[0],
            rotated[1] + self.translation[1],
            rotated[2] + self.translation[2],
        ]
    }

    /// The placement that results from applying the rigid transform of the unit quaternion
    /// `rotation` and the translation `translation` (in project coordinates) over `self`: the
    /// rotation composes with the placement's, the translation is rotated and added, the scale
    /// is unchanged. Point-pair alignment builds its result this way.
    ///
    /// # Errors
    ///
    /// [`PlacementError`] when `translation` contains a non-finite value or `rotation` holds
    /// non-finite components or has zero length.
    pub fn apply_rigid(
        self,
        rotation: [f64; 4],
        translation: [f64; 3],
    ) -> Result<Self, PlacementError> {
        if !translation.into_iter().all(f64::is_finite) {
            return Err(PlacementError::NonFiniteTranslation);
        }
        if !rotation.into_iter().all(f64::is_finite) {
            return Err(PlacementError::NonFiniteRotation);
        }
        let combined = compose_rotation(rotation, self.rotation);
        let length = combined
            .iter()
            .fold(0.0_f64, |acc, value| acc.hypot(*value));
        if !length.is_finite() || length == 0.0 {
            return Err(PlacementError::InvalidRotation);
        }
        let rotated = rotate_by(rotation, self.translation);
        Self::new(
            [
                rotated[0] + translation[0],
                rotated[1] + translation[1],
                rotated[2] + translation[2],
            ],
            combined.map(|value| value / length),
            self.scale,
        )
    }

    /// The placement with its scale multiplied by `factor`; a unit override rescales the
    /// placement this way when the unit that interprets the source changes.
    ///
    /// # Errors
    ///
    /// [`PlacementError::InvalidScale`] when the product is not finite and positive.
    pub fn rescaled(self, factor: f64) -> Result<Self, PlacementError> {
        let scale = self.scale * factor;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(PlacementError::InvalidScale);
        }
        Ok(Self {
            translation: self.translation,
            rotation: self.rotation,
            scale,
        })
    }
}

/// The image of `point` rotated by the unit quaternion `rotation` in x, y, z, w order.
#[must_use]
pub fn rotate_by(rotation: [f64; 4], point: [f64; 3]) -> [f64; 3] {
    // The cross products of the quaternion's vector part with the point, twice: v + w*t + u×t
    // for t = 2(u×v), the standard unit-quaternion rotation.
    let [ux, uy, uz, w] = rotation;
    let [vx, vy, vz] = point;
    let cross = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
    let t = cross.map(|value| value * 2.0);
    let cross2 = [
        uy * t[2] - uz * t[1],
        uz * t[0] - ux * t[2],
        ux * t[1] - uy * t[0],
    ];
    [
        vx + w * t[0] + cross2[0],
        vy + w * t[1] + cross2[1],
        vz + w * t[2] + cross2[2],
    ]
}

/// The composition `outer` after `inner` of two quaternions in x, y, z, w order, not normalized.
#[must_use]
pub fn compose_rotation(outer: [f64; 4], inner: [f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = outer;
    let [bx, by, bz, bw] = inner;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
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

    #[test]
    fn unit_codes_round_trip_and_reject_unknown_codes() {
        let units = [
            LengthUnit::Metre,
            LengthUnit::Millimetre,
            LengthUnit::Centimetre,
            LengthUnit::Kilometre,
            LengthUnit::Foot,
            LengthUnit::Inch,
        ];
        for unit in units {
            assert_eq!(LengthUnit::from_code(unit.code()), Some(unit));
        }
        assert_eq!(LengthUnit::from_code(6), None);
    }

    #[test]
    fn transform_point_applies_scale_rotation_and_translation() {
        // A half turn about z (x, y, z, w order) of a source point at one on x, with the
        // millimetre unit scale, then one metre up: −2 on x, 1 on z.
        let placement = Placement::new([0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 0.0], 2.0);
        assert_eq!(
            placement.ok().map(|p| p.transform_point([1.0, 0.0, 0.0])),
            Some([-2.0, 0.0, 1.0])
        );
    }

    #[test]
    fn rigid_application_composes_rotation_and_moves_the_translation() {
        let placement = Placement::new([1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], 1.0);
        let fit = placement
            .and_then(|p| p.apply_rigid([0.0, 0.0, 1.0, 0.0], [2.0, 0.0, 0.0]))
            .ok();
        // The fit's half turn about z moves the old translation to −x before its own
        // translation is added; the scale is unchanged.
        assert_eq!(
            fit.map(|p| (p.translation(), p.rotation(), p.scale())),
            Some(([1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], 1.0))
        );
        assert_eq!(
            fit.map(|p| p.transform_point([0.0, 0.0, 0.0])),
            Some([1.0, 0.0, 0.0])
        );
    }

    #[test]
    fn rescaling_rejects_factors_that_break_the_scale() {
        let placement = Placement::new([1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], 2.0);
        assert_eq!(
            placement
                .and_then(|p| p.rescaled(0.5))
                .ok()
                .map(|p| p.scale()),
            Some(1.0)
        );
        assert_eq!(
            placement
                .and_then(|p| p.rescaled(-1.0))
                .ok()
                .map(|p| p.scale()),
            None
        );
        assert_eq!(
            placement
                .and_then(|p| p.rescaled(f64::INFINITY))
                .ok()
                .map(|p| p.scale()),
            None
        );
    }
}
