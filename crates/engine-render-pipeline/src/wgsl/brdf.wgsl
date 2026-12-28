// engine::brdf - the engine's light-independent shading math, shared by the
// 3D and sprite implementations of engine::material.
const ENGINE_PI: f32 = 3.14159265;

// The surface a material lights.
struct EngineSurface {
    // Linear base colour.
    albedo: vec3<f32>,
    metallic: f32,
    // Unit world-space normal (facing the viewer for two-sided surfaces).
    normal: vec3<f32>,
    // Perceptual roughness 0..1 (squared for GGX; floored at 0.045).
    roughness: f32,
}

// (1 - (d / range)^4)^2: 1 near the light, 0 at and beyond `range`.
fn engine_range_window(distance: f32, range: f32) -> f32 {
    let ratio = distance / range;
    let square = ratio * ratio;
    let window = clamp(1.0 - square * square, 0.0, 1.0);
    return window * window;
}

// Windowed inverse-square falloff (distances below 1 cm are clamped).
fn engine_distance_falloff(distance: f32, range: f32) -> f32 {
    return engine_range_window(distance, range) / max(distance * distance, 0.0001);
}

struct EngineBrdf {
    diffuse: vec3<f32>,
    specular: vec3<f32>,
}

// GGX / Trowbridge-Reitz, separable Smith, Schlick Fresnel and
// energy-weighted Lambert, for light direction `l`.
fn engine_brdf(surface: EngineSurface, v: vec3<f32>, l: vec3<f32>) -> EngineBrdf {
    let n = surface.normal;
    let roughness = max(surface.roughness, 0.045);
    let alpha = roughness * roughness;
    let a2 = alpha * alpha;
    let nv = max(dot(n, v), 0.0001);
    let nl = max(dot(n, l), 0.0);
    let half_vector = l + v;
    let h = half_vector / max(length(half_vector), 0.000001);
    let nh = max(dot(n, h), 0.0);
    let vh = max(dot(v, h), 0.0);
    let f0 = mix(vec3<f32>(0.04), surface.albedo, surface.metallic);
    let denom = nh * nh * (a2 - 1.0) + 1.0;
    let distribution = a2 / max(ENGINE_PI * denom * denom, 0.0000001);
    let gv = 2.0 * nv / (nv + sqrt(a2 + (1.0 - a2) * nv * nv));
    let gl = 2.0 * nl / max(nl + sqrt(a2 + (1.0 - a2) * nl * nl), 0.000001);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - vh, 0.0, 1.0), 5.0);
    var brdf: EngineBrdf;
    brdf.specular = distribution * gv * gl * fresnel / max(4.0 * nv * nl, 0.000001);
    brdf.diffuse = (vec3<f32>(1.0) - fresnel) * (1.0 - surface.metallic) * surface.albedo / ENGINE_PI;
    return brdf;
}

// Built-in mesh layers. The surface contract stays usable by sprite and
// custom shaders without adding fields to EngineSurface.
struct EngineLayers {
    coat: vec2<f32>, // weight, perceptual roughness
    sheen: vec4<f32>, // linear tint, weight
}

fn engine_coat_fresnel(cosine: f32) -> f32 {
    return 0.04 + 0.96 * pow(1.0 - saturate(cosine), 5.0);
}

// Remix the already lit substrate with local lobes. The outgoing directional
// reflectance reserved for each layer is removed from the substrate. Use
// symmetric bounds for the incident and outgoing directions for reciprocity.
fn engine_layered_light(layers: EngineLayers, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>,
                        extent: f32, irradiance: vec3<f32>, substrate: vec3<f32>) -> vec3<f32> {
    let nv = saturate(dot(n, v));
    let nl = saturate(dot(n, l));
    var result = substrate;
    if layers.sheen.w > 0.0 {
        // The projected integral of (1 - N.L)^2 is pi/6. Normalising
        // the fabric lobe bounds its albedo by weight * (1 - N.V)^2.
        let gv = (1.0 - nv) * (1.0 - nv);
        let gl = (1.0 - nl) * (1.0 - nl);
        let weight = layers.sheen.w;
        let fabric = layers.sheen.rgb * (6.0 / ENGINE_PI * gv * gl * weight);
        result = result * (1.0 - weight * max(gv, gl)) + fabric * irradiance;
    }
    if layers.coat.x > 0.0 {
        let fv = engine_coat_fresnel(nv);
        let fl = engine_coat_fresnel(nl);
        let h = (v + l) / max(length(v + l), 0.000001);
        let fh = engine_coat_fresnel(dot(v, h));
        // White metal isolates the unit-Fresnel Smith GGX lobe. Bound the
        // peak at grazing angles and broaden for a finite area emitter.
        let alpha = min(1.0, max(0.02, layers.coat.y * layers.coat.y) + extent);
        let coat = EngineSurface(vec3<f32>(1.0), 1.0, n, sqrt(alpha));
        let lobe = engine_brdf(coat, v, l).specular;
        let reflected = layers.coat.x * min(fh, min(fv, fl));
        result = result * (1.0 - layers.coat.x * max(fv, fl)) + lobe * reflected * irradiance;
    }
    return result;
}
