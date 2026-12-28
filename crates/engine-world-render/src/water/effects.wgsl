
// Shared by water.wgsl and underwater.wgsl (appended to both): the body's opt-in effects.
// Each shader declares `var<uniform> effects: Effects` at its own binding.
struct Effects {
    local_from_world: mat4x4<f32>,
    // x: exclusion box count; y: 1 with reflections; z: scattering strength.
    flags: vec4<f32>,
    // x: near extent; y: reach (0: the authored grid); z: centre snap step.
    lod: vec4<f32>,
    half_extent: array<vec4<f32>, 8>,
    box_from_world: array<mat4x4<f32>, 8>,
    // The interaction grid: xy its (x, z) corner, zw its size, in water-local metres.
    field: vec4<f32>,
    // x: samples per side (0: no interaction); y: deep foam depth.
    field_info: vec4<f32>,
}

// Whether world point p is inside an exclusion volume (engine_water::ExclusionBox).
fn excluded(p: vec3<f32>) -> bool {
    for (var i = 0u; i < u32(effects.flags.x); i++) {
        let q = abs((effects.box_from_world[i] * vec4<f32>(p, 1.0)).xyz);
        if all(q <= effects.half_extent[i].xyz) {
            return true;
        }
    }
    return false;
}

// Metres of the segment a..b inside exclusion volumes (overlapping boxes count twice,
// bounded by the segment).
fn excluded_length(a: vec3<f32>, b: vec3<f32>) -> f32 {
    let total = distance(a, b);
    var inside = 0.0;
    for (var i = 0u; i < u32(effects.flags.x); i++) {
        let o = (effects.box_from_world[i] * vec4<f32>(a, 1.0)).xyz;
        var d = (effects.box_from_world[i] * vec4<f32>(b, 1.0)).xyz - o;
        d = select(d, vec3<f32>(1.0e-6), abs(d) < vec3<f32>(1.0e-6));
        let h = effects.half_extent[i].xyz;
        let t0 = (-h - o) / d;
        let t1 = (h - o) / d;
        let near = min(t0, t1);
        let far = max(t0, t1);
        let enter = max(max(near.x, near.y), max(near.z, 0.0));
        let leave = min(min(far.x, far.y), min(far.z, 1.0));
        inside += max(leave - enter, 0.0) * total;
    }
    return min(inside, total);
}
