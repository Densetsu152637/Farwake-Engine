// Geometry-only extension to the lit fragment. The second stream holds
// thickness along the local face normal and conservative planar clearance.
fn engine_geometry_direct(surface: EngineSurface, input: Output, v: vec3<f32>,
                          sun: f32, derivative: vec3<f32>) -> vec3<f32> {
    var profile: EngineDiffusion;
    if material.scatter.w > 0.0 && surface.metallic < 1.0 && length(derivative) > 0.0 {
        let n = normalize(derivative);
        let model = engine_world_from_local(input.object);
        let linear = mat3x3<f32>(model[0].xyz, model[1].xyz, model[2].xyz);
        // Plane separation scales by 1/|A^-T n_local| = |A^T n_world|.
        let thickness = input.distances.x * length(transpose(linear) * n);
        profile = engine_diffusion(n, material.scatter, material.scatter_tint, thickness);
        // 1/sqrt(max row sum of A^-1 A^-T) bounds the smallest scale
        // from below, including under shear. Exact for orthogonal columns.
        let normal = engine_normal_from_local(input.object);
        let m = mat3x3<f32>(normal[0].xyz, normal[1].xyz, normal[2].xyz);
        let gram = transpose(m) * m;
        let sums = abs(gram[0]) + abs(gram[1]) + abs(gram[2]);
        let scale = inverseSqrt(max(max(sums.x, sums.y), sums.z));
        let distance = material.scatter.rgb;
        let radius = max(distance.x, max(distance.y, distance.z));
        let reach = clamp(input.distances.y * scale, 0.0, radius);
        let fraction = reach / max(radius, 0.000001);
        profile.tangent *= fraction;
        profile.bitangent *= fraction;
        let ratio = vec3<f32>(reach) / max(distance, vec3<f32>(0.000001));
        profile.weight = exp(-0.5 * ratio * ratio);
    }
    let layers = EngineLayers(material.coat.xy, material.sheen);
    let point = EngineLightPoint(surface, input.world, v, material.options.w > 0.5, profile, layers);
    return engine_direct_at(point, input.position.xy, sun);
}
