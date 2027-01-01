//! Spatial queries over a [`NavMesh`]: corners, projection, raycast, random points and edge
//! distance. Each honours a [`NavFilter`]; dynamic obstacles of an overlay are not consulted.
use super::areas::Rules;
use super::{NavFilter, NavLocation, NavMesh, QuerySettings, valid_point};
use crate::error::{Error, Result, ensure};
use glam::{DVec2, Vec2};
use std::cmp::Ordering;
use std::collections::{BTreeSet, VecDeque};

const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

/// The outcome of [`NavMesh::raycast`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavRaycast {
    /// Whether the ray left the walkable surface before reaching its end.
    pub hit: bool,
    /// The point where the ray stopped, on the mesh.
    pub position: [f32; 3],
    /// XZ normal of the edge that was hit, facing back into the mesh; zero without a hit.
    pub normal: [f32; 2],
    /// Fraction of the requested XZ segment that was walked, `0..=1`.
    pub fraction: f32,
}
/// The nearest edge of the walkable surface, from [`NavMesh::distance_to_edge`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavEdge {
    /// XZ distance from the projected position to the edge.
    pub distance: f32,
    /// The closest point of the edge.
    pub position: [f32; 3],
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
/// A fraction in `0..1`.
fn unit(state: &mut u64) -> f32 {
    (splitmix(state) >> 40) as f32 / (1_u64 << 24) as f32
}

/// Sign of (corner - start) cross (end - start), using the original f32 coordinates.
fn exact_orientation(start: DVec2, corner: DVec2, end: DVec2) -> Ordering {
    // Each product of two widened f32 values fits exactly in f64 (at most 48 bits).
    // Expanding before subtraction preserves offsets far below the corner's precision.
    let terms = [
        start.x * corner.y,
        -start.y * corner.x,
        corner.x * end.y,
        -corner.y * end.x,
        end.x * start.y,
        -end.y * start.x,
    ];
    let mut expansion = [0.; 6];
    for (i, mut carry) in terms.into_iter().enumerate() {
        // TwoSum keeps each addition's exact residual in the lower component.
        for part in &mut expansion[..i] {
            let sum = carry + *part;
            let rounded_part = sum - carry;
            *part = (carry - (sum - rounded_part)) + (*part - rounded_part);
            carry = sum;
        }
        expansion[i] = carry;
    }
    // Non-overlapping components have the sign of the largest nonzero one.
    expansion
        .into_iter()
        .rev()
        .find(|&part| part != 0.)
        .map_or(Ordering::Equal, |part| part.total_cmp(&0.))
}

fn crossing_order(start: DVec2, corner: DVec2, end: DVec2, [tx, tz]: [f64; 2]) -> Ordering {
    // Two differences and one multiplication per product. A conservative error bound
    // selects the exact predicate for close values without treating them as ties.
    const ROUNDING_BOUND: f64 = 8. * f64::EPSILON;
    let scale = tx.max(tz);
    if scale == 0. {
        return Ordering::Equal;
    }
    if (tx - tz).abs() > ROUNDING_BOUND * scale {
        return tx.total_cmp(&tz);
    }
    let order = exact_orientation(start, corner, end);
    // Comparing the X and Z fractions flips the sign if their denominators disagree.
    if (end.x < start.x) != (end.y < start.y) {
        order.reverse()
    } else {
        order
    }
}

impl NavMesh {
    /// The four corners of every baked polygon, in polygon order, for debug drawing and
    /// sampling.
    pub fn polygon_corners(&self) -> impl ExactSizeIterator<Item = [[f32; 3]; 4]> + '_ {
        (0..self.polygons.len()).map(|i| self.corners_of(i))
    }
    /// The area of polygon `polygon`, if it exists.
    pub fn polygon_area(&self, polygon: usize) -> Option<u8> {
        self.polygons.get(polygon).map(|p| p.area)
    }
    fn cell_min(&self, polygon: usize) -> Vec2 {
        let cell = self.polygons[polygon].cell;
        Vec2::new(cell[0] as f32, cell[1] as f32) * self.settings.cell_size
    }
    pub(super) fn corners_of(&self, polygon: usize) -> [[f32; 3]; 4] {
        let min = self.cell_min(polygon);
        let s = self.settings.cell_size;
        [
            min,
            min + Vec2::new(s, 0.),
            min + Vec2::splat(s),
            min + Vec2::new(0., s),
        ]
        .map(|v| self.polygons[polygon].point(v))
    }
    /// All permitted layers across this edge, in baked link order.
    fn neighbors(
        &self,
        polygon: usize,
        side: [i32; 2],
        rules: &Rules,
    ) -> impl Iterator<Item = usize> {
        let source = &self.polygons[polygon];
        let target = [source.cell[0] + side[0], source.cell[1] + side[1]];
        source.links.iter().copied().filter(move |&n| {
            let other = &self.polygons[n];
            other.cell == target && rules.passable(other.area)
        })
    }
    fn neighbor(&self, polygon: usize, side: [i32; 2], rules: &Rules) -> Option<usize> {
        self.neighbors(polygon, side, rules).next()
    }
    /// Resolve both links together so a second lookup cannot substitute a different layer.
    fn corner_destination(
        &self,
        polygon: usize,
        [x, z]: [[i32; 2]; 2],
        rules: &Rules,
    ) -> Option<usize> {
        let through = |first, second| {
            self.neighbors(polygon, first, rules)
                .find_map(|via| self.neighbor(via, second, rules))
        };
        through(x, z).or_else(|| through(z, x))
    }
    /// Polygons connected to `start` under the rules.
    fn reachable(&self, start: usize, rules: &Rules, limit: usize) -> Result<BTreeSet<usize>> {
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            for side in SIDES {
                if let Some(next) = self.neighbor(node, side, rules)
                    && seen.insert(next)
                {
                    ensure!(
                        seen.len() <= limit.max(1),
                        Error::LimitExceeded("navigation reachability budget exceeded")
                    );
                    queue.push_back(next);
                }
            }
        }
        Ok(seen)
    }
    /// Projects (samples) `position` onto the closest polygon the filter may walk, within
    /// `query.max_distance`.
    ///
    /// # Errors
    ///
    /// The errors of [`NavMesh::nearest`] and [`NavFilter::validate`].
    pub fn project(
        &self,
        position: [f32; 3],
        query: QuerySettings,
        filter: &NavFilter,
    ) -> Result<Option<NavLocation>> {
        let rules = Rules::new(self, filter)?;
        self.nearest_filtered(position, query, |i| !rules.passable(self.polygons[i].area))
    }
    /// Walks the surface in a straight XZ line from `start` (projected onto the mesh) towards
    /// `end` and reports where it first leaves the walkable area. `None` when `start` is off
    /// the mesh.
    ///
    /// At an exact corner, the ray takes the first pair of permitted links to the diagonal,
    /// trying every intermediate layer in baked order for X then Z before trying Z then X.
    /// Crossing costs two expansions. If neither order works, the first blocked edge in
    /// X-then-Z order determines the hit normal.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`NavMesh::project`]. Returns [`Error::Invalid`] for an invalid
    /// `end` and [`Error::LimitExceeded`] if the ray must cross more than `query.max_expansions`
    /// edges.
    pub fn raycast(
        &self,
        start: [f32; 3],
        end: [f32; 3],
        query: QuerySettings,
        filter: &NavFilter,
    ) -> Result<Option<NavRaycast>> {
        ensure!(
            valid_point(end),
            Error::Invalid("invalid navigation position")
        );
        let Some(from) = self.project(start, query, filter)? else {
            return Ok(None);
        };
        let rules = Rules::new(self, filter)?;
        let origin = Vec2::new(from.position[0], from.position[2]).as_dvec2();
        let end = Vec2::new(end[0], end[2]).as_dvec2();
        let delta = end - origin;
        let s = self.settings.cell_size;
        let x = [if delta.x > 0. { 1 } else { -1 }, 0];
        let z = [0, if delta.y > 0. { 1 } else { -1 }];
        let x_then_z = [x, z];
        let mut polygon = from.polygon;
        let mut remaining = query.max_expansions;
        let exhausted = Error::LimitExceeded("navigation raycast budget exceeded");
        loop {
            let cell = self.polygons[polygon].cell;
            let boundary = |axis: usize| {
                let d = delta[axis];
                let edge = f64::from((cell[axis] + i32::from(d > 0.)) as f32 * s);
                let after = (end[axis] - edge) * d.signum();
                if d == 0. || after <= 0. {
                    // No crossing before the endpoint. Use the fraction 1 / (1 + 0).
                    return (edge, 1., 0.);
                }
                let before = (edge - origin[axis]) * d.signum();
                (edge, before.max(0.), after)
            };
            let (edge_x, before_x, after_x) = boundary(0);
            let (edge_z, before_z, after_z) = boundary(1);
            if after_x == 0. && after_z == 0. {
                return Ok(Some(NavRaycast {
                    hit: false,
                    position: self.polygons[polygon].point(end.as_vec2()),
                    normal: [0.; 2],
                    fraction: 1.,
                }));
            }
            // Compare before / (before + after) without rounding either quotient.
            // Reversing the segment swaps the two products at a shared corner.
            let tx = before_x * after_z;
            let tz = before_z * after_x;
            let order = crossing_order(origin, DVec2::new(edge_x, edge_z), end, [tx, tz]);
            let sides = if order.is_eq() {
                if let Some(next) = self.corner_destination(polygon, x_then_z, &rules) {
                    remaining = remaining.checked_sub(2).ok_or(exhausted)?;
                    polygon = next;
                    continue;
                }
                // No route connects. Follow the X-first prefix to report its blocked edge.
                &x_then_z[..]
            } else if order.is_lt() {
                &x_then_z[..1]
            } else {
                &x_then_z[1..]
            };
            for &side in sides {
                let Some(next) = self.neighbor(polygon, side, &rules) else {
                    let t = if order.is_le() {
                        before_x / (before_x + after_x)
                    } else {
                        before_z / (before_z + after_z)
                    };
                    return Ok(Some(NavRaycast {
                        hit: true,
                        position: self.polygons[polygon].point((origin + delta * t).as_vec2()),
                        normal: [-side[0] as f32, -side[1] as f32],
                        fraction: t as f32,
                    }));
                };
                remaining = remaining.checked_sub(1).ok_or(exhausted)?;
                polygon = next;
            }
        }
    }
    /// A pseudo-random point within XZ `radius` of `center` on the surface connected to it,
    /// determined by `seed` alone. `None` when `center` is off the mesh.
    ///
    /// # Errors
    ///
    /// The errors of [`NavMesh::project`]; [`Error::Invalid`] when `radius` is outside
    /// `0..=100_000`; [`Error::LimitExceeded`] when more than `query.max_expansions` polygons
    /// are connected.
    pub fn random_reachable_point(
        &self,
        center: [f32; 3],
        radius: f32,
        seed: u64,
        query: QuerySettings,
        filter: &NavFilter,
    ) -> Result<Option<NavLocation>> {
        ensure!(
            radius.is_finite() && (0.0..=100_000.).contains(&radius),
            Error::Invalid("invalid navigation radius")
        );
        let Some(from) = self.project(center, query, filter)? else {
            return Ok(None);
        };
        let rules = Rules::new(self, filter)?;
        let c = Vec2::new(center[0], center[2]);
        let s = self.settings.cell_size;
        let near: Vec<usize> = self
            .reachable(from.polygon, &rules, query.max_expansions)?
            .into_iter()
            .filter(|&i| {
                let min = self.cell_min(i);
                c.clamp(min, min + Vec2::splat(s)).distance(c) <= radius
            })
            .collect();
        let Some(&fallback) = near.first() else {
            return Ok(None);
        };
        let mut state = seed;
        for _ in 0..64 {
            let polygon = near[(splitmix(&mut state) % near.len() as u64) as usize];
            let p = self.cell_min(polygon) + Vec2::new(unit(&mut state), unit(&mut state)) * s;
            if p.distance(c) <= radius {
                return Ok(Some(NavLocation {
                    polygon,
                    position: self.polygons[polygon].point(p),
                }));
            }
        }
        // A small intersection can miss every random sample. Return the
        // nearest point on a reachable cell intersecting the original disk.
        let min = self.cell_min(fallback);
        Ok(Some(NavLocation {
            polygon: fallback,
            position: self.polygons[fallback].point(c.clamp(min, min + Vec2::splat(s))),
        }))
    }
    /// The closest edge of the surface connected to `position`, measured on XZ. `None` when
    /// `position` is off the mesh.
    ///
    /// # Errors
    ///
    /// The errors of [`NavMesh::project`]; [`Error::LimitExceeded`] when more than
    /// `query.max_expansions` polygons are connected.
    pub fn distance_to_edge(
        &self,
        position: [f32; 3],
        query: QuerySettings,
        filter: &NavFilter,
    ) -> Result<Option<NavEdge>> {
        let Some(from) = self.project(position, query, filter)? else {
            return Ok(None);
        };
        let rules = Rules::new(self, filter)?;
        let p = Vec2::new(from.position[0], from.position[2]);
        let mut best: Option<NavEdge> = None;
        for polygon in self.reachable(from.polygon, &rules, query.max_expansions)? {
            let min = self.cell_min(polygon);
            let s = self.settings.cell_size;
            for side in SIDES {
                if self.neighbor(polygon, side, &rules).is_some() {
                    continue;
                }
                let (a, b) = match side {
                    [1, 0] => (min + Vec2::new(s, 0.), min + Vec2::splat(s)),
                    [-1, 0] => (min, min + Vec2::new(0., s)),
                    [0, 1] => (min + Vec2::new(0., s), min + Vec2::splat(s)),
                    _ => (min, min + Vec2::new(s, 0.)),
                };
                let edge = b - a;
                let q = a + edge * ((p - a).dot(edge) / edge.length_squared()).clamp(0., 1.);
                let distance = q.distance(p);
                if best.is_none_or(|e| distance < e.distance) {
                    best = Some(NavEdge {
                        distance,
                        position: self.polygons[polygon].point(q),
                    });
                }
            }
        }
        Ok(best)
    }
}

#[cfg(test)]
mod tests;
