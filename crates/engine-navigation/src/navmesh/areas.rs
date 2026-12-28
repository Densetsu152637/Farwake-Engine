//! Area types and the per-query filters that price or forbid them.
use super::NavMesh;
use crate::error::{Error, Result, ensure};
use serde::{Deserialize, Serialize};

/// Most area definitions a bake, and most entries each list of a [`NavFilter`], may hold.
pub const MAX_AREAS: usize = 32;
/// Most [`AreaVolume`]s one bake may hold.
pub const MAX_AREA_VOLUMES: usize = 4096;
/// The area of every polygon that no [`AreaVolume`] covers.
pub const DEFAULT_AREA: u8 = 0;
const COST_RANGE: std::ops::RangeInclusive<f32> = 0.01..=1000.;

fn one() -> f32 {
    1.
}

/// One area type of a baked mesh.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaDefinition {
    /// Identifier named by volumes and filters; [`DEFAULT_AREA`] redefines the default area.
    pub id: u8,
    /// Multiplier on the cost of entering a polygon of this area, `0.01..=1000`.
    #[serde(default = "one")]
    pub cost: f32,
    /// Whether paths avoid the area unless a [`NavFilter`] includes it.
    #[serde(default)]
    pub blocked: bool,
}
/// An axis-aligned box that gives the floors inside it an area type. Later volumes win.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaVolume {
    /// Area of the covered polygons: a defined id or [`DEFAULT_AREA`].
    pub area: u8,
    /// Minimum corner; every coordinate must be below the matching `max` one.
    pub min: [f32; 3],
    /// Maximum corner.
    pub max: [f32; 3],
}
/// A cost override for one area in a [`NavFilter`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaCost {
    /// The area.
    pub area: u8,
    /// Multiplier replacing the baked one, `0.01..=1000`.
    pub cost: f32,
}
/// What one query may walk and what it pays, on top of the baked area definitions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NavFilter {
    /// Areas to walk although they are blocked by default.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<u8>,
    /// Areas never to walk (wins over `include`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<u8>,
    /// Cost overrides; a cost alone does not unblock an area.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<AreaCost>,
}
impl NavFilter {
    /// Checks the list sizes and costs.
    ///
    /// # Errors
    ///
    /// [`Error::LimitExceeded`] when a list holds more than [`MAX_AREAS`] entries;
    /// [`Error::Invalid`] when a cost is outside `0.01..=1000` or non-finite.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.include.len() <= MAX_AREAS
                && self.exclude.len() <= MAX_AREAS
                && self.costs.len() <= MAX_AREAS,
            Error::LimitExceeded("navigation filter exceeds the area limit")
        );
        ensure!(
            self.costs.iter().all(|c| COST_RANGE.contains(&c.cost)),
            Error::Invalid("invalid area cost")
        );
        Ok(())
    }
}
/// Checks the authored areas and volumes of a bake.
pub(super) fn validate_areas(areas: &[AreaDefinition], volumes: &[AreaVolume]) -> Result<()> {
    ensure!(
        areas.len() <= MAX_AREAS,
        Error::LimitExceeded("navigation area definition limit exceeded")
    );
    ensure!(
        volumes.len() <= MAX_AREA_VOLUMES,
        Error::LimitExceeded("navigation area volume limit exceeded")
    );
    for (i, area) in areas.iter().enumerate() {
        ensure!(
            COST_RANGE.contains(&area.cost),
            Error::Invalid("invalid area cost")
        );
        ensure!(
            areas[..i].iter().all(|other| other.id != area.id),
            Error::Invalid("duplicate area id")
        );
    }
    for volume in volumes {
        ensure!(
            volume.area == DEFAULT_AREA || areas.iter().any(|a| a.id == volume.area),
            Error::Invalid("area volume names an undefined area")
        );
        ensure!(
            super::valid_point(volume.min)
                && super::valid_point(volume.max)
                && volume.min.iter().zip(volume.max).all(|(a, b)| *a < b),
            Error::Invalid("invalid area volume")
        );
    }
    Ok(())
}
/// A filter resolved against the area definitions of one mesh.
pub(super) struct Rules {
    cost: [f32; 256],
    passable: [bool; 256],
    /// Cheapest multiplier any passable area can have, at most 1 (keeps A* admissible).
    pub(super) min_cost: f32,
}
impl Rules {
    pub(super) fn new(mesh: &NavMesh, filter: &NavFilter) -> Result<Self> {
        filter.validate()?;
        let mut cost = [1.; 256];
        let mut passable = [true; 256];
        for area in &mesh.settings.areas {
            cost[usize::from(area.id)] = area.cost;
            passable[usize::from(area.id)] = !area.blocked;
        }
        for &id in &filter.include {
            passable[usize::from(id)] = true;
        }
        for &id in &filter.exclude {
            passable[usize::from(id)] = false;
        }
        for c in &filter.costs {
            cost[usize::from(c.area)] = c.cost;
        }
        let min_cost = (0..256)
            .filter(|&i| passable[i])
            .fold(1.0_f32, |m, i| m.min(cost[i]));
        Ok(Self {
            cost,
            passable,
            min_cost,
        })
    }
    pub(super) fn passable(&self, area: u8) -> bool {
        self.passable[usize::from(area)]
    }
    pub(super) fn cost(&self, area: u8) -> f32 {
        self.cost[usize::from(area)]
    }
}
