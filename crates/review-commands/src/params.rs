//! The parameter types shared by the review commands. Every parameter struct is a closed
//! object: unknown properties fail the parameter schema, and the document layer bounds
//! lengths and counts.

use review_model::LengthUnit;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A length unit as command parameters name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnitParam {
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

impl UnitParam {
    /// The model's unit the parameter names.
    #[must_use]
    pub const fn unit(self) -> LengthUnit {
        match self {
            Self::Metre => LengthUnit::Metre,
            Self::Millimetre => LengthUnit::Millimetre,
            Self::Centimetre => LengthUnit::Centimetre,
            Self::Kilometre => LengthUnit::Kilometre,
            Self::Foot => LengthUnit::Foot,
            Self::Inch => LengthUnit::Inch,
        }
    }
}

impl From<LengthUnit> for UnitParam {
    fn from(unit: LengthUnit) -> Self {
        match unit {
            LengthUnit::Metre => Self::Metre,
            LengthUnit::Millimetre => Self::Millimetre,
            LengthUnit::Centimetre => Self::Centimetre,
            LengthUnit::Kilometre => Self::Kilometre,
            LengthUnit::Foot => Self::Foot,
            LengthUnit::Inch => Self::Inch,
        }
    }
}

/// The storage mode of a review document as command parameters name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModeParam {
    /// Store source references and review data without scene caches.
    Linked,
    /// Embed scene caches for enabled sources.
    Packaged,
}

impl ModeParam {
    /// The model's storage mode the parameter names.
    #[must_use]
    pub const fn mode(self) -> review_model::DocumentMode {
        match self {
            Self::Linked => review_model::DocumentMode::Linked,
            Self::Packaged => review_model::DocumentMode::Packaged,
        }
    }
}

/// A model source's external location: either a file path, or all three fields of a pinned
/// Arc Hub version. The command refuses every other combination, exactly as the document
/// schema's own validator does.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceParams {
    /// The path of the source file; set for a file reference, absent for a Hub reference.
    pub path: Option<String>,
    /// The Hub project identifier; set for a Hub reference.
    pub hub_project: Option<String>,
    /// The Hub file identifier; set for a Hub reference.
    pub hub_file: Option<String>,
    /// The immutable Hub version identifier; set for a Hub reference.
    pub hub_version: Option<String>,
}
