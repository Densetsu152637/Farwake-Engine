use crate::*;
use std::collections::{BTreeMap, BTreeSet};

fn floor(input: &mut BakeInput, min: [f32; 2], max: [f32; 2]) {
    let n = input.vertices.len() as u32;
    input.vertices.extend([
        [min[0], 0., min[1]],
        [max[0], 0., min[1]],
        [max[0], 0., max[1]],
        [min[0], 0., max[1]],
    ]);
    input
        .triangles
        .extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
}
fn input(floors: &[([f32; 2], [f32; 2])]) -> BakeInput {
    let mut input = BakeInput {
        vertices: vec![],
        triangles: vec![],
        obstacles: vec![],
        settings: BakeSettings {
            cell_size: 0.5,
            agent_radius: 0.,
            ..Default::default()
        },
    };
    for (min, max) in floors {
        floor(&mut input, *min, *max);
    }
    input
}
fn open() -> BakeInput {
    input(&[([0., 0.], [10., 10.])])
}
fn islands() -> NavMesh {
    bake(&input(&[([0., 0.], [4., 10.]), ([6., 0.], [10., 10.])])).unwrap()
}
fn with_area(input: &mut BakeInput, area: AreaDefinition, min: [f32; 2], max: [f32; 2]) {
    if input.settings.areas.iter().all(|a| a.id != area.id) {
        input.settings.areas.push(area);
    }
    input.settings.area_volumes.push(AreaVolume {
        area: area.id,
        min: [min[0], -1., min[1]],
        max: [max[0], 1., max[1]],
    });
}
fn area(id: u8, cost: f32, blocked: bool) -> AreaDefinition {
    AreaDefinition { id, cost, blocked }
}
fn query() -> QuerySettings {
    QuerySettings {
        max_expansions: 65_536,
        ..Default::default()
    }
}
fn route(mesh: &NavMesh, filter: &NavFilter) -> NavPath {
    mesh.find_route_filtered([1., 0., 5.], [9., 0., 5.], query(), None, filter, false)
        .unwrap()
        .route
        .path
}
fn points(path: NavPath) -> Vec<[f32; 3]> {
    match path {
        NavPath::Reached { points, .. } => points,
        other => panic!("{other:?}"),
    }
}
fn max_z(points: &[[f32; 3]]) -> f32 {
    points.iter().map(|p| p[2]).fold(f32::MIN, f32::max)
}

#[test]
fn area_types_make_a_path_cheaper_dearer_and_blocked() {
    let straight = points(route(&bake(&open()).unwrap(), &NavFilter::default()));
    assert_eq!(straight, vec![[1., 0., 5.], [9., 0., 5.]]);

    let mut cheap = open();
    with_area(&mut cheap, area(1, 0.1, false), [0., 8.], [10., 9.]);
    let path = points(route(&bake(&cheap).unwrap(), &NavFilter::default()));
    assert!(max_z(&path) >= 7.99, "the cheap road is taken: {path:?}");

    let mut dear = open();
    with_area(&mut dear, area(2, 20., false), [4., 2.], [6., 8.]);
    let path = points(route(&bake(&dear).unwrap(), &NavFilter::default()));
    assert!(
        path.iter().any(|p| p[2] <= 2.01 || p[2] >= 7.99),
        "the dear area is walked around: {path:?}"
    );

    let mut shut = open();
    with_area(&mut shut, area(3, 1., true), [4., 0.], [6., 10.]);
    let mesh = bake(&shut).unwrap();
    assert_eq!(route(&mesh, &NavFilter::default()), NavPath::Unreachable);
    assert_eq!(
        mesh.find_path([1., 0., 5.], [9., 0., 5.], query()).unwrap(),
        NavPath::Unreachable
    );
    let include = NavFilter {
        include: vec![3],
        ..Default::default()
    };
    assert_eq!(points(route(&mesh, &include)), straight);
}

#[test]
fn two_filters_take_different_routes_by_exclusion_and_cost_override() {
    let mut input = open();
    with_area(&mut input, area(1, 1., false), [4., 3.], [6., 7.]);
    with_area(&mut input, area(2, 1., false), [0., 8.], [10., 9.]);
    let mesh = bake(&input).unwrap();
    let default = points(route(&mesh, &NavFilter::default()));
    assert!(
        default.iter().all(|p| (p[2] - 5.).abs() < 0.01),
        "{default:?}"
    );
    let excluding = NavFilter {
        exclude: vec![1],
        ..Default::default()
    };
    let path = points(route(&mesh, &excluding));
    assert!((6.99..7.99).contains(&max_z(&path)), "{path:?}");
    let road = NavFilter {
        costs: vec![AreaCost {
            area: 2,
            cost: 0.05,
        }],
        ..Default::default()
    };
    let path = points(route(&mesh, &road));
    assert!(max_z(&path) >= 7.99, "{path:?}");
}

#[test]
fn unreachable_target_gives_a_partial_path_only_on_request() {
    let mesh = islands();
    let search = |goal, partial| {
        mesh.find_route_filtered(
            [1., 0., 5.],
            goal,
            query(),
            None,
            &NavFilter::default(),
            partial,
        )
        .unwrap()
    };
    let whole = search([9., 0., 5.], false);
    assert_eq!(whole.route.path, NavPath::Unreachable);
    assert!(!whole.partial);
    let part = search([9., 0., 5.], true);
    assert!(part.partial);
    let end = *points(part.route.path).last().unwrap();
    assert!(
        (end[0] - 4.).abs() < 0.01 && (end[2] - 5.).abs() < 0.01,
        "{end:?}"
    );
    // A goal far off the mesh also ends at the closest reachable point.
    let far = search([50., 0., 5.], true);
    assert!(far.partial);
    assert!((points(far.route.path).last().unwrap()[0] - 4.).abs() < 0.01);
    let reachable = search([3., 0., 5.], true);
    assert!(!reachable.partial);
    assert_eq!(points(reachable.route.path).last(), Some(&[3., 0., 5.]));
}

#[test]
fn projection_snaps_onto_the_walkable_surface() {
    let mut input = open();
    with_area(&mut input, area(1, 1., true), [4., 0.], [6., 10.]);
    let mesh = bake(&input).unwrap();
    let all = NavFilter::default();
    let wide = QuerySettings {
        max_distance: 5.,
        ..Default::default()
    };
    let up = mesh.project([2., 3., 5.25], wide, &all).unwrap().unwrap();
    assert_eq!(up.position, [2., 0., 5.25]);
    let beside = mesh.project([4.5, 0., 5.25], wide, &all).unwrap().unwrap();
    assert_eq!(beside.position, [4., 0., 5.25]);
    let off = mesh.project([20., 0., 5.], QuerySettings::default(), &all);
    assert_eq!(off.unwrap(), None);
}

fn unit_cells(cells: &[[f32; 3]]) -> BakeInput {
    let mut grid = input(&[]);
    grid.settings.cell_size = 1.;
    for &[x, height, z] in cells {
        let first = grid.vertices.len();
        floor(&mut grid, [x, z], [x + 1., z + 1.]);
        for vertex in &mut grid.vertices[first..] {
            vertex[1] = height;
        }
    }
    grid
}

#[test]
fn raycast_corner_crosses_either_l_in_both_directions_with_two_expansions() {
    let a = [0.5, 0., 0.5];
    let b = [1.5, 0., 1.5];
    let filter = NavFilter::default();
    for side in [[0., 0., 1.], [1., 0., 0.]] {
        let mesh = bake(&unit_cells(&[[0.; 3], side, [1., 0., 1.]])).unwrap();
        for (start, end) in [(a, b), (b, a)] {
            let mut limits = query();
            limits.max_expansions = 2;
            let ray = mesh.raycast(start, end, limits, &filter).unwrap().unwrap();
            assert!(!ray.hit, "{start:?} via {side:?}: {ray:?}");
            assert_eq!(ray.position, end);
            assert_eq!(ray.fraction, 1.);
            assert_eq!(ray.normal, [0.; 2]);
            limits.max_expansions = 1;
            assert!(matches!(
                mesh.raycast(start, end, limits, &filter),
                Err(Error::LimitExceeded("navigation raycast budget exceeded"))
            ));
        }
    }
}

#[test]
fn raycast_corner_requires_both_links_even_when_the_first_step_is_walkable() {
    // The X neighbour is reachable from the start but too low to step up to the diagonal.
    let mut grid = unit_cells(&[[0.; 3], [1., -0.25, 0.], [0., 0.25, 1.], [1., 0.5, 1.]]);
    with_area(&mut grid, area(1, 1., false), [0.1, 1.1], [0.9, 1.9]);
    let mesh = bake(&grid).unwrap();
    let a = [0.5, 0., 0.5];
    let b = [1.5, 0.5, 1.5];
    let filter = NavFilter {
        exclude: vec![1],
        ..Default::default()
    };
    for (start, end, normal) in [(a, b, [0., -1.]), (b, a, [1., 0.])] {
        let ray = mesh
            .raycast(start, end, query(), &NavFilter::default())
            .unwrap()
            .unwrap();
        assert!(!ray.hit, "{ray:?}");
        assert_eq!(ray.position, end);
        let blocked = mesh.raycast(start, end, query(), &filter).unwrap().unwrap();
        assert!(blocked.hit, "{blocked:?}");
        assert_eq!(blocked.fraction, 0.5);
        assert_eq!(blocked.normal, normal);
    }
}

#[test]
fn raycast_corner_follows_the_connected_layer_regardless_of_bake_order() {
    let lower = [1., 0., 0.];
    let upper = [1., 0.25, 0.];
    let a = [0.5, 0.1, 0.5];
    let b = [1.5, 0.25, 1.5];
    for [first, second] in [[lower, upper], [upper, lower]] {
        // Both layers link to A, but the lower ceiling prevents a step up to B.
        let mut grid = unit_cells(&[[0., 0.1, 0.], first, second, [1., 0.25, 1.]]);
        grid.settings.agent_height = 0.1;
        grid.settings.max_step = 0.3;
        grid.settings.areas.push(area(1, 1., false));
        grid.settings.area_volumes.push(AreaVolume {
            area: 1,
            min: [1.1, 0.2, 0.1],
            max: [1.9, 0.3, 0.9],
        });
        let mesh = bake(&grid).unwrap();
        let all = NavFilter::default();
        let exclude_upper = NavFilter {
            exclude: vec![1],
            ..Default::default()
        };
        for (start, end) in [(a, b), (b, a)] {
            let cast = |max_expansions, filter: &NavFilter| {
                let limits = QuerySettings {
                    max_expansions,
                    ..query()
                };
                mesh.raycast(start, end, limits, filter)
            };
            let ray = cast(2, &all).unwrap().unwrap();
            assert!(!ray.hit, "{start:?} to {end:?}, first {first:?}: {ray:?}");
            assert_eq!(ray.position, end);
            assert_eq!(ray.fraction, 1.);
            assert!(matches!(
                cast(1, &all),
                Err(Error::LimitExceeded("navigation raycast budget exceeded"))
            ));
            let wall = cast(2, &exclude_upper).unwrap().unwrap();
            assert!(wall.hit, "{wall:?}");
            assert_eq!(wall.fraction, 0.5);
        }
    }
}

#[test]
fn raycast_corner_cannot_enter_an_excluded_diagonal() {
    let mut grid = input(&[([0., 0.], [2., 2.])]);
    grid.settings.cell_size = 1.;
    with_area(&mut grid, area(1, 1., false), [1.1, 1.1], [1.9, 1.9]);
    let filter = NavFilter {
        exclude: vec![1],
        ..Default::default()
    };
    let ray = bake(&grid)
        .unwrap()
        .raycast([0.5, 0., 0.5], [1.5, 0., 1.5], query(), &filter)
        .unwrap()
        .unwrap();
    assert!(ray.hit);
    assert_eq!(ray.position, [1., 0., 1.]);
    assert_eq!(ray.normal, [0., -1.]);
}

#[test]
fn raycast_corner_blocks_disconnected_diagonals_in_both_directions() {
    let mesh = bake(&unit_cells(&[[0.; 3], [1., 0., 1.]])).unwrap();
    let a = [0.5, 0., 0.5];
    let b = [1.5, 0., 1.5];
    for (start, end, normal) in [(a, b, [-1., 0.]), (b, a, [1., 0.])] {
        let ray = mesh
            .raycast(start, end, query(), &NavFilter::default())
            .unwrap()
            .unwrap();
        assert!(ray.hit);
        assert_eq!(ray.position, [1., 0., 1.]);
        assert_eq!(ray.fraction, 0.5);
        assert_eq!(ray.normal, normal);
    }
}

#[test]
fn raycast_corner_keeps_nearby_crossings_in_geometric_order() {
    let mesh = bake(&unit_cells(&[[0.; 3], [0., 0., 1.], [1., 0., 1.]])).unwrap();
    let cast = |z| {
        mesh.raycast([0.5, 0., 0.5], [1.5, 0., z], query(), &NavFilter::default())
            .unwrap()
            .unwrap()
    };
    let wall = cast(1.5 - f32::EPSILON);
    assert!(wall.hit);
    assert_eq!(wall.normal, [-1., 0.]);
    assert_eq!(wall.fraction, 0.5);
    assert!(!cast(1.5 + f32::EPSILON).hit);

    let a = [0.5, 0., 0.5 - f32::EPSILON / 2.];
    let b = [1.5, 0., 1.5];
    for (start, end, normal) in [(a, b, [-1., 0.]), (b, a, [0., 1.])] {
        let wall = mesh
            .raycast(start, end, query(), &NavFilter::default())
            .unwrap()
            .unwrap();
        assert!(wall.hit, "{start:?} to {end:?}: {wall:?}");
        assert_eq!(wall.normal, normal);
    }
}

#[test]
fn raycast_corner_preserves_crossing_order_when_f32_fractions_round_together() {
    // At x = 1 the stored endpoints give z = 0.99999998758..., inside cell (1, 0)
    // immediately after crossing. Both boundary fractions can round to 0.5.
    let a = [0.1, 0., 0.2];
    let b = [1.9, 0., 1.8];
    let blocked = bake(&unit_cells(&[[0.; 3], [0., 0., 1.], [1., 0., 1.]])).unwrap();
    let clear = bake(&unit_cells(&[[0.; 3], [1., 0., 0.], [1., 0., 1.]])).unwrap();
    let filter = NavFilter::default();
    for (start, end, normal) in [(a, b, [-1., 0.]), (b, a, [0., 1.])] {
        let cast = |mesh: &NavMesh| mesh.raycast(start, end, query(), &filter).unwrap().unwrap();
        let wall = cast(&blocked);
        assert!(wall.hit, "{start:?} to {end:?}: {wall:?}");
        assert_eq!(wall.normal, normal);
        assert!((wall.fraction - 0.5).abs() <= f32::EPSILON);
        let ray = cast(&clear);
        assert!(!ray.hit, "{start:?} to {end:?}: {ray:?}");
    }
}

#[test]
fn raycast_corner_compares_distances_before_dividing() {
    // Both forward quotients round to 2/3 even in f64. The X offset still puts the
    // crossing just inside the missing cell, whichever endpoint starts the ray.
    let a = [f64::EPSILON as f32, 0., 0.];
    let b = [1.5, 0., 1.5];
    let mesh = bake(&unit_cells(&[[0.; 3], [0., 0., 1.], [1., 0., 1.]])).unwrap();
    for (start, end, normal) in [(a, b, [-1., 0.]), (b, a, [0., 1.])] {
        let wall = mesh
            .raycast(start, end, query(), &NavFilter::default())
            .unwrap()
            .unwrap();
        assert!(wall.hit, "{start:?} to {end:?}: {wall:?}");
        assert_eq!(wall.normal, normal);
    }
}

#[test]
fn raycast_corner_distinguishes_tiny_stored_offsets_from_exact_ties() {
    // 2^-55 is representable in f32 even though subtracting it from 1 rounds to 1 in f64.
    let tiny = (f64::EPSILON / 8.) as f32;
    let filter = NavFilter::default();
    for (sign, near_z, far_z) in [(1., 0., 1.), (-1., -1., -2.)] {
        let end = [1.5, 0., 1.5 * sign];
        let first = [0., 0., near_z];
        let last = [1., 0., far_z];
        for (side, offset, forward, reverse) in [
            ([0., 0., far_z], [tiny, 0., 0.], [-1., 0.], [0., sign]),
            (
                [1., 0., near_z],
                [0., 0., sign * tiny],
                [0., -sign],
                [1., 0.],
            ),
        ] {
            let mesh = bake(&unit_cells(&[first, side, last])).unwrap();
            let cast = |a, b| mesh.raycast(a, b, query(), &filter).unwrap().unwrap();
            assert!(!cast([0.; 3], end).hit);
            assert!(!cast(end, [0.; 3]).hit);
            for (a, b, normal) in [(offset, end, forward), (end, offset, reverse)] {
                let wall = cast(a, b);
                assert!(wall.hit, "{a:?} to {b:?}: {wall:?}");
                assert_eq!(wall.normal, normal);
                assert_eq!(wall.position, [1., 0., sign]);
            }
        }
    }
}

#[test]
fn raycast_stops_at_the_first_edge() {
    let mesh = bake(&open()).unwrap();
    let cast = |end| {
        mesh.raycast([1., 0., 1.25], end, query(), &NavFilter::default())
            .unwrap()
            .unwrap()
    };
    let clear = cast([5., 0., 1.25]);
    assert!(!clear.hit);
    assert_eq!(clear.position, [5., 0., 1.25]);
    let wall = cast([21., 0., 1.25]);
    assert!(wall.hit);
    assert!((wall.position[0] - 10.).abs() < 1e-4, "{wall:?}");
    assert_eq!(wall.normal, [-1., 0.]);
    assert!((wall.fraction - 0.45).abs() < 1e-4, "{wall:?}");
    let gap = islands()
        .raycast(
            [1., 0., 1.25],
            [9., 0., 1.25],
            query(),
            &NavFilter::default(),
        )
        .unwrap()
        .unwrap();
    assert!(gap.hit && (gap.position[0] - 4.).abs() < 1e-4, "{gap:?}");
}

#[test]
fn a_star_respects_the_rounded_cost_of_a_long_detour() {
    let mut input = input(&[([0., 0.], [101., 3.])]);
    input.settings.cell_size = 1.;
    input.settings.areas.push(area(0, 0.01049, false));
    with_area(&mut input, area(1, 1., true), [1., 1.], [100., 2.]);
    with_area(&mut input, area(2, 0.051, false), [99., 0.], [100., 1.]);
    let mesh = bake(&input).unwrap();
    // Both corridors must be intact across the floor's shared diagonal.
    assert_eq!(mesh.polygon_count(), 101 * 3);
    let cells: BTreeMap<_, _> = mesh.polygons.iter().map(|p| (p.cell, p)).collect();
    for x in 0..101 {
        for z in 0..3 {
            let cell = [x, z];
            let polygon = cells[&cell];
            let area = match cell {
                [1..=99, 1] => 1,
                [99, 0] => 2,
                _ => DEFAULT_AREA,
            };
            assert_eq!(polygon.area, area, "{cell:?}");
            let links: BTreeSet<_> = polygon
                .links
                .iter()
                .map(|&i| mesh.polygons[i].cell)
                .collect();
            let neighbors: BTreeSet<_> = [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]]
                .into_iter()
                .filter(|p| cells.contains_key(p))
                .collect();
            assert_eq!(links, neighbors, "{cell:?}");
        }
    }
    let path = mesh
        .find_route([0.5, 0., 0.5], [100.5, 0., 0.5], query(), None)
        .unwrap();
    // The upper route is 104 cheap steps. The lower is 99 cheap steps plus 0.051.
    assert!((path.cost - 1.04).abs() < 1e-6, "{path:?}");
    assert!(max_z(&points(path.path)) > 1.9);
}

#[test]
fn a_reachable_sample_never_exceeds_the_unprojected_radius() {
    let mesh = bake(&open()).unwrap();
    let center = [-0.25, 0., 5.];
    let sample = |radius, seed| {
        mesh.random_reachable_point(center, radius, seed, query(), &NavFilter::default())
            .unwrap()
    };
    assert!(sample(0.1, 5).is_none());
    for seed in 0..20 {
        let p = sample(0.3, seed).unwrap().position;
        assert!((p[0] - center[0]).hypot(p[2] - center[2]) <= 0.3, "{p:?}");
    }
}

#[test]
fn seeded_random_points_are_reachable_and_inside_the_radius() {
    let mesh = islands();
    let sample = |seed, radius| {
        mesh.random_reachable_point([2., 0., 5.], radius, seed, query(), &NavFilter::default())
            .unwrap()
            .unwrap()
            .position
    };
    assert_eq!(sample(7, 1.5), sample(7, 1.5));
    let mut distinct = std::collections::BTreeSet::new();
    for seed in 0..100 {
        let p = sample(seed, 1.5);
        assert!((p[0] - 2.).hypot(p[2] - 5.) <= 1.5 + 1e-4, "{p:?}");
        distinct.insert(p.map(f32::to_bits));
        // The other island is within a huge radius but never reachable.
        assert!(sample(seed, 100.)[0] <= 4. + 1e-4);
    }
    assert!(distinct.len() > 50);
}

#[test]
fn distance_to_edge_finds_the_nearest_border() {
    let edge = bake(&open())
        .unwrap()
        .distance_to_edge([1.25, 0., 5.25], query(), &NavFilter::default())
        .unwrap()
        .unwrap();
    assert!((edge.distance - 1.25).abs() < 1e-4, "{edge:?}");
    assert_eq!(edge.position, [0., 0., 5.25]);
}

#[test]
fn invalid_and_excess_area_definitions_are_typed_errors() {
    for cost in [0., -1., 1001., f32::NAN] {
        let mut input = open();
        input.settings.areas.push(area(1, cost, false));
        assert!(matches!(bake(&input), Err(Error::Invalid(_))), "{cost}");
    }
    let mut input = open();
    input.settings.areas = (0..=MAX_AREAS as u8).map(|i| area(i, 1., false)).collect();
    assert!(matches!(bake(&input), Err(Error::LimitExceeded(_))));
    input.settings.areas = vec![area(1, 1., false); 2];
    assert!(matches!(bake(&input), Err(Error::Invalid(_))));
    let mesh = bake(&open()).unwrap();
    let filter = NavFilter {
        costs: vec![AreaCost { area: 1, cost: 0. }],
        ..Default::default()
    };
    assert!(matches!(
        mesh.project([1., 0., 1.], query(), &filter),
        Err(Error::Invalid(_))
    ));
    let filter = NavFilter {
        exclude: vec![0; MAX_AREAS + 1],
        ..Default::default()
    };
    assert!(matches!(
        mesh.project([1., 0., 1.], query(), &filter),
        Err(Error::LimitExceeded(_))
    ));
}

#[test]
fn a_mesh_without_areas_keeps_its_polygons_and_paths() {
    let mut plain = open();
    plain.obstacles.push(Obstacle {
        min: [4., -1., 3.],
        max: [6., 3., 7.],
    });
    let mut neutral = plain.clone();
    with_area(&mut neutral, area(1, 1., false), [0., 0.], [5., 5.]);
    let (plain, neutral) = (bake(&plain).unwrap(), bake(&neutral).unwrap());
    assert!(plain.polygon_corners().eq(neutral.polygon_corners()));
    for (from, to) in [
        ([1., 0., 5.], [9., 0., 5.]),
        ([1., 0., 1.], [9., 0., 9.]),
        ([9., 0., 2.], [2., 0., 8.]),
    ] {
        assert_eq!(
            plain.find_path(from, to, query()).unwrap(),
            neutral.find_path(from, to, query()).unwrap()
        );
    }
}

#[test]
fn polygon_corners_expose_the_baked_quads() {
    let mesh = bake(&input(&[([0., 0.], [1., 1.])])).unwrap();
    assert_eq!(mesh.polygon_corners().len(), mesh.polygon_count());
    assert_eq!(mesh.polygon_count(), 4);
    assert_eq!(
        mesh.polygon_corners().next().unwrap(),
        [[0., 0., 0.], [0.5, 0., 0.], [0.5, 0., 0.5], [0., 0., 0.5]]
    );
    assert_eq!(mesh.polygon_area(0), Some(DEFAULT_AREA));
}

#[test]
fn overlapping_cost_volumes_keep_the_highest_cost_through_removal_and_clear() {
    let mesh = bake(&open()).unwrap();
    let mut overlay = NavOverlay::new(&mesh);
    let shape = DynamicShape::Box {
        min: [0., -1., 0.],
        max: [10., 1., 10.],
    };
    for id in 1..=64 {
        overlay
            .set_cost_obstacle(&mesh, id, shape, id as f32)
            .unwrap();
    }
    assert_eq!(overlay.cost_multiplier(0), 64.);
    let snapshot = overlay.clone();
    for id in 32..=64 {
        assert!(overlay.remove_obstacle(id));
    }
    assert_eq!(overlay.cost_multiplier(0), 31.);
    assert_eq!(snapshot.cost_multiplier(0), 64.);
    overlay.set_obstacle(&mesh, 31, shape).unwrap();
    assert_eq!(overlay.cost_multiplier(0), 30.);
    assert!(overlay.is_blocked(0));
    overlay.clear_obstacles();
    assert_eq!(overlay.cost_multiplier(0), 1.);
    assert_eq!(overlay.blocked_polygons(), 0);
    assert_eq!(overlay.obstacle_count(), 0);
}

#[test]
fn cost_obstacle_reroutes_without_blocking_and_removal_restores() {
    let mesh = bake(&open()).unwrap();
    let mut overlay = NavOverlay::new(&mesh);
    let shape = DynamicShape::Box {
        min: [4., -1., 3.],
        max: [6., 1., 7.],
    };
    let covered = overlay.set_cost_obstacle(&mesh, 1, shape, 50.).unwrap();
    assert!(covered > 0);
    assert_eq!(overlay.blocked_polygons(), 0);
    let path = |overlay: &NavOverlay| {
        points(
            mesh.find_route([1., 0., 5.], [9., 0., 5.], query(), Some(overlay))
                .unwrap()
                .path,
        )
    };
    let around = path(&overlay);
    assert!(
        around.iter().any(|p| p[2] <= 3.01 || p[2] >= 6.99),
        "{around:?}"
    );
    assert!(overlay.remove_obstacle(1));
    assert_eq!(path(&overlay), vec![[1., 0., 5.], [9., 0., 5.]]);
    assert!(matches!(
        overlay.set_cost_obstacle(&mesh, 1, shape, 0.5),
        Err(Error::Invalid(_))
    ));
}
