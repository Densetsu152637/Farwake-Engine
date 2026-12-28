//! Rivers: flow continuity (constant discharge), the cross-section profile, locating points
//! and the ribbon mesh.
use engine_water::{RiverSettings, RiverSpline};
use glam::Vec2;

fn river() -> RiverSettings {
    RiverSettings {
        points: vec![
            [0.0, 2.0, 0.0],
            [20.0, 1.5, 5.0],
            [40.0, 1.0, -5.0],
            [60.0, 0.5, 0.0],
        ],
        widths: vec![6.0, 4.0, 9.0, 3.0],
        depths: vec![1.0, 1.5, 0.6, 2.0],
        flow_speed: 1.2,
        subdivisions: 12,
    }
}

/// Discharge through every section, integrated across the width (256-point midpoint rule of
/// the parabolic profile times depth), equals `Q = flow_speed * width_0 * depth_0` within
/// 0.1 %, while the mean speed changes with the section area.
#[test]
fn flow_is_continuous_along_the_river() {
    let spline = RiverSpline::new(&river()).unwrap();
    let q = spline.discharge();
    assert!((q - 1.2 * 6.0 * 1.0).abs() < 1.0e-5);
    let mut speeds = Vec::new();
    for s in spline.samples() {
        let steps = 256;
        let dn = s.width / steps as f32;
        let flux: f32 = (0..steps)
            .map(|i| {
                let n = -0.5 * s.width + (i as f32 + 0.5) * dn;
                spline.speed_at(s.width, s.depth, n) * s.depth * dn
            })
            .sum();
        assert!(
            (flux - q).abs() < 1.0e-3 * q,
            "flux {flux} vs {q} at {}",
            s.distance
        );
        speeds.push(spline.mean_speed(s.width, s.depth));
    }
    let (lo, hi) = speeds
        .iter()
        .fold((f32::INFINITY, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
    eprintln!("discharge {q} m^3/s, mean speed {lo:.3}..{hi:.3} m/s");
    // Narrowest x shallowest section (9 x 0.6 = 5.4 m^2 vs 3 x 2 = 6 m^2 vs 6 x 1).
    assert!(hi > 1.3 && lo < 1.2);
}

#[test]
fn located_points_carry_the_flow_profile() {
    let spline = RiverSpline::new(&river()).unwrap();
    let centre = spline.locate(Vec2::new(0.0, 0.0));
    assert!(centre.inside);
    assert!(centre.offset.abs() < 1.0e-4);
    assert!((centre.height - 2.0).abs() < 1.0e-4);
    let mean = spline.mean_speed(6.0, 1.0);
    // Centreline speed is 1.5 x the mean; the flow follows the tangent.
    assert!((centre.velocity.length() - 1.5 * mean).abs() < 1.0e-4);
    assert!(centre.velocity.normalize().dot(centre.tangent) > 0.9999);
    // Near a bank the flow slows to zero; beyond it the point is outside.
    let t = spline.samples()[0].tangent;
    let side = Vec2::new(t.x, t.z).normalize().perp();
    let near_bank = spline.locate(side * 2.94);
    assert!((near_bank.offset - 2.94).abs() < 1.0e-3, "{near_bank:?}");
    assert!(near_bank.inside && near_bank.velocity.length() < 0.15 * mean);
    let outside = spline.locate(side * 3.2);
    assert!(!outside.inside);
    assert_eq!(outside.velocity, glam::Vec3::ZERO);
    // Arc length grows downstream and ends at the spline length.
    let end = spline.locate(Vec2::new(60.0, 0.0));
    assert!((end.distance - spline.length()).abs() < 1.0e-3);
    assert!(spline.length() > 60.0);
    // Downstream: the flow at the end points along +X (the last span heads east).
    assert!(end.tangent.x > 0.5);
}

#[test]
fn ribbon_spans_the_banks() {
    let spline = RiverSpline::new(&river()).unwrap();
    let (positions, uvs, indices) = spline.ribbon(4);
    let samples = spline.samples().len();
    assert_eq!(samples, 3 * 12 + 1);
    assert_eq!(positions.len(), samples * 5);
    assert_eq!(uvs.len(), positions.len());
    assert_eq!(indices.len(), (samples - 1) * 4 * 6);
    // First row: bank to bank across width 6 at the source, at the surface height.
    let width = positions[0].distance(positions[4]);
    assert!((width - 6.0).abs() < 1.0e-3, "{width}");
    assert!(positions[..5].iter().all(|p| (p.y - 2.0).abs() < 1.0e-5));
    // Triangles face up.
    for tri in indices.chunks(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| positions[i as usize]);
        assert!((b - a).cross(c - a).y > 0.0);
    }
}

#[test]
fn river_end_sections_include_the_corners_and_stop_the_flow() {
    for axis in [Vec2::Y, Vec2::new(0.6, 0.8)] {
        let river = RiverSpline::new(&RiverSettings {
            points: [-12.0, 12.0].map(|d| [d * axis.x, 0.0, d * axis.y]).into(),
            widths: vec![12.0],
            ..Default::default()
        })
        .unwrap();
        for sign in [-1.0, 1.0] {
            let outward = sign * axis;
            for across in [-6.0, 0.0, 6.0] {
                let edge = 12.0 * outward + across * axis.perp();
                assert!(river.locate(edge).inside, "edge {edge}");
                assert!(river.locate(edge - outward * 0.01).inside);
                let beyond = river.locate(edge + outward * 0.01);
                assert!(!beyond.inside, "outside {edge}");
                assert_eq!(beyond.velocity, glam::Vec3::ZERO);
            }
            assert!(!river.locate(outward * 20.0).inside);
            assert!(!river.locate(outward * 12.0 + 6.01 * axis.perp()).inside);
        }
    }
}

#[test]
fn finite_ribbon_excludes_extensions_of_both_legs_at_a_bend() {
    let river = RiverSpline::new(&RiverSettings {
        points: vec![[0., 0., 0.], [10., 0., 0.], [10., 0., 10.]],
        widths: vec![4.],
        subdivisions: 1,
        ..Default::default()
    })
    .unwrap();
    for p in [
        Vec2::new(30., -1.),
        Vec2::new(12.01, -0.1),
        Vec2::new(11., -8.),
    ] {
        let point = river.locate(p);
        assert!(!point.inside, "{p} {point:?}");
        assert_eq!(point.velocity, glam::Vec3::ZERO);
    }
    let first = river.locate(Vec2::new(4., 0.25));
    let second = river.locate(Vec2::new(11., 7.));
    assert!(first.inside && first.velocity.x > 0.);
    assert!(second.inside && second.velocity.z > 0.);
}

#[test]
fn finite_ribbon_includes_all_translated_end_corners_only_up_to_the_edge() {
    let river = RiverSpline::new(&RiverSettings {
        points: vec![[4096., 0., 4096.], [4120., 0., 4128.]],
        widths: vec![12.],
        subdivisions: 1,
        ..Default::default()
    })
    .unwrap();
    let (vertices, _, _) = river.ribbon(4);
    let axis = Vec2::new(0.6, 0.8);
    for (row, outward) in [(0, -axis), (5, axis)] {
        for (column, side) in [(0, -axis.perp()), (4, axis.perp())] {
            let v = vertices[row + column];
            let corner = Vec2::new(v.x, v.z);
            assert!(river.locate(corner).inside, "corner {corner}");
            for direction in [outward, side] {
                let outside = river.locate(corner + 0.01 * direction);
                assert!(!outside.inside, "{corner} {direction}");
                assert_eq!(outside.velocity, glam::Vec3::ZERO);
            }
        }
    }
}

#[test]
fn finite_ribbon_can_turn_behind_its_source_and_keep_sloping_flow() {
    let river = RiverSpline::new(&RiverSettings {
        points: vec![
            [0., 0., 0.],
            [10., 0., 0.],
            [10., 0., 10.],
            [-10., -10., 10.],
        ],
        widths: vec![4., 4., 4., 8.],
        depths: vec![1., 1., 1., 3.],
        subdivisions: 1,
        ..Default::default()
    })
    .unwrap();
    let p = river.locate(Vec2::new(-5., 10.));
    assert!(p.inside && p.velocity.x < 0. && p.velocity.y < 0.);
    assert!((p.height + 7.5).abs() < 1e-5);
    assert!((p.width - 7.).abs() < 1e-5 && (p.depth - 2.5).abs() < 1e-5);
    assert!((p.velocity.length() - 1.5 * river.discharge() / (7. * 2.5)).abs() < 1e-5);
    assert!(!river.locate(Vec2::new(-5., 0.)).inside);
}

#[test]
fn finite_ribbon_keeps_the_covering_leg_when_a_nearer_leg_misses() {
    let river = RiverSpline::new(&RiverSettings {
        points: vec![[0., 0., 0.], [10., 0., 0.], [10., 0., 4.], [0., 0., 4.]],
        widths: vec![8., 8., 0.5, 0.5],
        subdivisions: 1,
        ..Default::default()
    })
    .unwrap();
    // The narrow returning leg is closer, but only the wide source covers p.
    let p = river.locate(Vec2::new(2., 2.1));
    assert!(p.inside && p.velocity.x > 0. && p.width == 8., "{p:?}");
}

#[test]
fn rejects_invalid_rivers() {
    let mut bad = river();
    bad.points.truncate(1);
    assert_eq!(
        RiverSpline::new(&bad).unwrap_err().code,
        "water.river.invalid"
    );
    let mut bad = river();
    bad.widths = vec![1.0, 2.0];
    assert!(RiverSpline::new(&bad).is_err());
    let mut bad = river();
    bad.points[1] = bad.points[0];
    assert!(RiverSpline::new(&bad).is_err());
    let mut bad = river();
    bad.flow_speed = -1.0;
    assert!(RiverSpline::new(&bad).is_err());
}
