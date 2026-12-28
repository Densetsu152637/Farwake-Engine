// Fraction of segment a..b inside a water exclusion. The opaque pass,
// transparent replay and underwater pass use the same slab intersection.
fn engine_box_fraction(a: vec3<f32>, b: vec3<f32>, box_from_world: mat4x4<f32>, h: vec3<f32>) -> f32 {
    let o = (box_from_world * vec4<f32>(a, 1.0)).xyz;
    let d = (box_from_world * vec4<f32>(b - a, 0.0)).xyz;
    let stationary = abs(d) < vec3<f32>(1.0e-6);
    if any(select(vec3<f32>(0.0), abs(o) - h, stationary) > vec3<f32>(0.0)) { return 0.0; }
    let safe = select(d, vec3<f32>(1.0), stationary);
    let t0 = (-h - o) / safe;
    let t1 = (h - o) / safe;
    let near = select(min(t0, t1), vec3<f32>(0.0), stationary);
    let far = select(max(t0, t1), vec3<f32>(1.0), stationary);
    let enter = max(max(near.x, near.y), max(near.z, 0.0));
    let leave = min(min(far.x, far.y), min(far.z, 1.0));
    return max(leave - enter, 0.0);
}
