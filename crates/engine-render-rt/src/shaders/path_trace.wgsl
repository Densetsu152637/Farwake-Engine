// Reference progressive path tracer. Appended to the ray-query and sampling
// libraries at group 0.
//
// Lambertian albedo and emission per material, a sky whose radiance is
// horizon + (zenith - horizon) * max(dir.y, 0) (constant when both are equal),
// cosine-weighted hemisphere sampling around the face-forwarded geometric
// normal, Russian roulette from bounce rr_start, and a running mean in
// Rgba32Float (w = accumulated sample count).

@group(1) @binding(2) var<storage, read> pt_materials: array<RtMaterialRecord>;

fn pt_material(index: u32) -> RtMaterialRecord {
    return pt_materials[min(index, pt_params.b.w - 1u)];
}

fn pt_radiance(origin_in: vec3<f32>, dir_in: vec3<f32>) -> vec3<f32> {
    var origin = origin_in;
    var dir = dir_in;
    var radiance = vec3<f32>(0.0);
    var throughput = vec3<f32>(1.0);
    let max_bounces = pt_params.a.w;
    let rr_start = pt_params.b.x;
    let mask = pt_params.b.z;
    let t_max = pt_params.c.x;
    for (var bounce = 0u; bounce <= max_bounces; bounce += 1u) {
        let hit = rt_closest_hit(origin, dir, 0.0, t_max, mask);
        if !hit.hit {
            radiance += throughput * rt_sky(dir, pt_params.sky_zenith.xyz, pt_params.sky_horizon.xyz);
            break;
        }
        let surface = rt_surface(hit, origin, dir);
        let material = pt_material(surface.material_index);
        radiance += throughput * material.emissive.xyz;
        if bounce == max_bounces {
            break;
        }
        var n = surface.geometric_normal;
        if dot(n, dir) > 0.0 {
            n = -n;
        }
        // Lambertian with cosine sampling: f cos / pdf = albedo.
        throughput *= material.albedo.xyz;
        if bounce + 1u >= rr_start {
            let p = clamp(max(throughput.x, max(throughput.y, throughput.z)), 0.05, 0.95);
            if rt_rand() >= p {
                break;
            }
            throughput /= p;
        }
        origin = surface.position + n * rt_offset(surface.position, pt_params.c.z);
        dir = rt_cosine_sample(n);
    }
    return radiance;
}
