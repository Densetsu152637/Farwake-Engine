//! Bounded, object-space bake for static closed triangle shells. Positions
//! are welded exactly so duplicated UV and normal seams remain connected.
use crate::content::{Mesh, Vertex};
use crate::{Error, Result};
use glam::DVec3;
use std::collections::HashMap;

const MAX_FACES: usize = 2048;

fn invalid(reason: &str) -> Error {
    Error::new("material.subsurface.geometry", reason)
}

struct Face {
    indices: [usize; 3],
    p: [DVec3; 3],
    normal: DVec3,
    adjacent: [usize; 3],
    shell: usize,
}

impl Face {
    fn center(&self) -> DVec3 {
        (self.p[0] + self.p[1] + self.p[2]) / 3.0
    }

    // Signed distance along a line through the receiver centroid.
    // Only the component containing the receiver can supply its exit.
    fn crossing(&self, origin: DVec3, direction: DVec3) -> Option<f64> {
        let denom = direction.dot(self.normal);
        if denom.abs() < 1e-10 {
            return None;
        }
        let t = (self.p[0] - origin).dot(self.normal) / denom;
        let hit = origin + t * direction;
        for i in 0..3 {
            let edge = self.p[(i + 1) % 3] - self.p[i];
            if edge.cross(hit - self.p[i]).dot(self.normal) < -1e-10 * edge.length_squared() {
                return None;
            }
        }
        Some(t)
    }
}

fn faces(mesh: &Mesh) -> Result<Vec<Face>> {
    let (triangles, tail) = mesh.indices.as_chunks::<3>();
    if triangles.is_empty()
        || triangles.len() > MAX_FACES
        || !tail.is_empty()
        || mesh.vertices.len() > MAX_FACES * 3
        || !mesh.uv2.is_empty()
        || (!mesh.normals.is_empty() && mesh.normals.len() != mesh.vertices.len())
    {
        return Err(invalid(
            "Geometry scattering requires 1..2048 triangles, at most 6144 vertices and a free second UV stream",
        ));
    }
    let mut faces = Vec::with_capacity(triangles.len());
    let mut edges = HashMap::new();
    for (index, triangle) in triangles.iter().enumerate() {
        let indices = triangle.map(|i| i as usize);
        if indices.iter().any(|&i| i >= mesh.vertices.len()) {
            return Err(invalid("Triangle index outside the mesh"));
        }
        let p = indices.map(|i| DVec3::from(mesh.vertices[i].position.map(f64::from)));
        let normal = (p[1] - p[0])
            .cross(p[2] - p[0])
            .try_normalize()
            .ok_or_else(|| invalid("Invalid or degenerate triangle"))?;
        let keys = indices.map(|i| {
            mesh.vertices[i]
                .position
                .map(|v| if v == 0.0 { 0 } else { v.to_bits() })
        });
        for i in 0..3 {
            let edge = (keys[i], keys[(i + 1) % 3]);
            if edges.insert(edge, (index, i)).is_some() {
                return Err(invalid("Non-manifold edge or inconsistent winding"));
            }
        }
        faces.push(Face {
            indices,
            p,
            normal,
            adjacent: [0; 3],
            shell: usize::MAX,
        });
    }
    for ((a, b), &(owner, slot)) in &edges {
        let &(other, _) = edges
            .get(&(*b, *a))
            .ok_or_else(|| invalid("Geometry scattering needs a closed shell"))?;
        faces[owner].adjacent[slot] = other;
    }
    for root in 0..faces.len() {
        if faces[root].shell != usize::MAX {
            continue;
        }
        let mut work = vec![root];
        while let Some(i) = work.pop() {
            if faces[i].shell != usize::MAX {
                continue;
            }
            faces[i].shell = root;
            work.extend(faces[i].adjacent);
        }
    }
    Ok(faces)
}

// Supporting half-spaces of every crease bounding the local planar patch.
// A non-convex patch can lose reach, but never gains it across a boundary.
// Minima of affine distances interpolate conservatively within each fan.
fn clearance(face: &Face, faces: &[Face], points: &[DVec3; 7]) -> [f64; 7] {
    let mut reach = [f64::INFINITY; 7];
    let same_plane = |f: &Face| {
        f.normal.dot(face.normal) > 1.0 - 1e-10
            && (f.p[0] - face.p[0]).dot(face.normal).abs() < 1e-7 * (face.p[1] - face.p[0]).length()
    };
    for other in faces
        .iter()
        .filter(|f| f.shell == face.shell && same_plane(f))
    {
        for (i, &adjacent) in other.adjacent.iter().enumerate() {
            if same_plane(&faces[adjacent]) {
                continue;
            }
            let origin = other.p[i];
            let inward = other
                .normal
                .cross(other.p[(i + 1) % 3] - origin)
                .normalize();
            let distances = points.map(|p| (p - origin).dot(inward));
            if distances.iter().any(|&d| d < -1e-10) {
                return [0.0; 7];
            }
            for (r, d) in reach.iter_mut().zip(distances) {
                *r = r.min(d.max(0.0));
            }
        }
    }
    reach.map(|d| if d.is_finite() { d } else { 0.0 })
}

fn emit(mesh: &Mesh, out: &mut Mesh, face: &Face, faces: &[Face], depth: f64) -> Result<()> {
    let [a, b, c] = face.p;
    let points = [
        a,
        (a + b) * 0.5,
        b,
        (b + c) * 0.5,
        c,
        (c + a) * 0.5,
        face.center(),
    ];
    let reach = clearance(face, faces, &points);
    let corners = face.indices.map(|i| &mesh.vertices[i]);
    let base = out.vertices.len() as u32;
    for (i, p) in points.into_iter().enumerate() {
        let weights = match i {
            0 => [1., 0., 0.],
            1 => [0.5, 0.5, 0.],
            2 => [0., 1., 0.],
            3 => [0., 0.5, 0.5],
            4 => [0., 0., 1.],
            5 => [0.5, 0., 0.5],
            _ => [1. / 3.; 3],
        };
        let uv = std::array::from_fn(|j| (0..3).map(|k| weights[k] * corners[k].uv[j]).sum());
        let color = std::array::from_fn(|j| (0..3).map(|k| weights[k] * corners[k].color[j]).sum());
        out.vertices.push(Vertex {
            position: p.as_vec3().to_array(),
            uv,
            color,
        });
        if !mesh.normals.is_empty() {
            out.normals.push(std::array::from_fn(|j| {
                (0..3)
                    .map(|k| weights[k] * mesh.normals[face.indices[k]][j])
                    .sum()
            }));
        }
        let data = [depth as f32, reach[i] as f32];
        if !data.iter().all(|v| v.is_finite()) || data[0] <= 0.0 {
            return Err(invalid("Geometry distances out of range"));
        }
        out.uv2.push(data);
    }
    for i in 0..6 {
        out.indices.extend([base + 6, base + i, base + (i + 1) % 6]);
    }
    Ok(())
}

/// Build a separate static render mesh with per-face thickness and a
/// crease-limited footprint in the second vertex stream. The input is unchanged.
///
/// # Errors
/// Rejects occupied UV2, open, degenerate or inconsistently wound shells,
/// missing exits, and meshes above the bounded triangle/vertex limits.
pub fn bake_subsurface_geometry(mesh: &Mesh) -> Result<Mesh> {
    let faces = faces(mesh)?;
    let mut volumes = vec![0.0; faces.len()];
    for face in &faces {
        let origin = faces[face.shell].p[0];
        let [a, b, c] = face.p.map(|p| p - origin);
        volumes[face.shell] += a.dot(b.cross(c));
    }
    let mut out = Mesh::default();
    for (index, face) in faces.iter().enumerate() {
        let center = face.center();
        let volume = volumes[face.shell];
        if volume == 0.0 {
            return Err(invalid("Shell encloses no volume"));
        }
        let inward = -face.normal * volume.signum();
        let depth = faces
            .iter()
            .enumerate()
            .filter(|(i, f)| *i != index && f.shell == face.shell)
            .filter_map(|(_, f)| f.crossing(center, inward))
            .filter(|d| *d > 1e-10)
            .min_by(f64::total_cmp)
            .ok_or_else(|| invalid("Missing exit on the same closed shell"))?;
        emit(mesh, &mut out, face, &faces, depth)?;
    }
    Ok(out)
}
