#import engine::opaque_snapshot

// Parallel rays for an orthographic view.
fn engine_glass_view(v: vec3<f32>) -> vec3<f32> {
    return select(v, engine_view.world_from_view[2].xyz, engine_view.clip_from_view[3][3] > 0.5);
}

// x diffuse scale, y lighting scale, z transmitted fraction. The existing
// dielectric BRDF has F0=0.04. Approximate a different IOR by the ratio of
// view Fresnel terms, compensating diffuse so it fades only by transmission.
fn engine_glass_weights(n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = material.glass.x;
    if t == 0.0 { return vec3<f32>(1.0, 1.0, 0.0); }
    let ior = material.glass.y;
    let ratio = (ior - 1.0) / (ior + 1.0);
    let edge = pow(1.0 - saturate(abs(dot(n, engine_glass_view(v)))), 5.0);
    let fresnel = select(mix(ratio * ratio, 1.0, edge), 0.0, ior == 1.0);
    let scale = mix(1.0, fresnel / mix(0.04, 1.0, edge), t);
    return vec3<f32>((1.0 - t) / max(scale, 0.000001), scale, t * (1.0 - fresnel));
}

fn engine_glass_result(surface: vec4<f32>, world: vec3<f32>, frag: vec3<f32>,
                       n: vec3<f32>, v: vec3<f32>, transmission: f32) -> vec4<f32> {
    let view = engine_glass_view(v);
    let front = select(-n, n, dot(n, view) >= 0.0);
    let ray = refract(-view, front, 1.0 / material.glass.y);
    let distance = material.glass.z / max(abs(dot(front, ray)), 0.001);
    let through = transmission * exp(-material.absorption.rgb * distance);
    // A straight ray with scalar transmission can leave the bent water
    // background in place. Sampling the glass snapshot here would substitute
    // the path from a different point on a tilted or wavy surface.
    let straight = material.glass.z == 0.0 || material.glass.y == 1.0;
    let preserve = engine_refracting() && straight && all(through == through.xxx);
    if preserve && through.x == 1.0 && all(surface.rgb == vec3<f32>(0.0)) {
        return vec4<f32>(0.0);
    }
    if material.glass.w > 0.5 && !preserve {
        let exit_world = world + ray * distance;
        let background = engine_opaque_snapshot(frag, exit_world);
        if background.a > 0.0 {
            if engine_refracting() {
                // Only light from the pane itself still needs its water path.
                engine_water_transmission = background.rgb * through;
                engine_water_through = through;
                return surface;
            }
            return vec4<f32>(surface.rgb + background.rgb * through, surface.a);
        }
    }
    // One blend factor can represent only scalar transmittance. Convert the
    // lit surface to straight alpha so its reflection survives the blend.
    let opacity = max(1.0 - dot(through, vec3<f32>(1.0 / 3.0)), 0.001);
    return vec4<f32>(min(surface.rgb / opacity, vec3<f32>(65504.0)), surface.a * opacity);
}
