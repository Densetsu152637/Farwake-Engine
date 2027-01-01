// engine::material - everything a material shader may use. Import it and
// write `vs_main`/`fs_main`; never declare bindings yourself.
#import engine::mesh
#import engine::lighting
#import engine::sun_contact
#import engine::submerged

struct EngineMaterial {
    tint: vec4<f32>,
    // x unlit, y metallic, z roughness, w receive shadows.
    options: vec4<f32>,
    // RGB distances and strength, RGB tint and sample count, then slab
    // thickness (-1 disables), red-channel flag, alpha cutoff (-1 disables) and emission-map flag.
    scatter: vec4<f32>,
    scatter_tint: vec4<f32>,
    slab: vec4<f32>,
    // Linear RGB radiance and occlusion strength (zero when absent).
    emission: vec4<f32>,
    // Coat weight and roughness, then fabric RGB and weight.
    coat: vec4<f32>,
    sheen: vec4<f32>,
    // Transmission, index of refraction, thickness and snapshot flag.
    glass: vec4<f32>,
    absorption: vec4<f32>,
}

@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;
@group(1) @binding(2) var metallic_roughness_map: texture_2d<f32>;
@group(1) @binding(3) var normal_map: texture_2d<f32>;
@group(2) @binding(0) var<uniform> material: EngineMaterial;
// x normal encoding (0 absent, 1 RGB, 2 built-in BC5 XY),
// y normal scale, z metallic-roughness map enabled,
// w blended mesh (drawn in the Transparent stage).
@group(2) @binding(2) var<uniform> maps: vec4<f32>;

fn engine_lit_direct(surface: EngineSurface, world: vec3<f32>, v: vec3<f32>, frag: vec2<f32>, sun: f32, red: f32) -> vec3<f32> {
    var profile: EngineDiffusion;
    if material.scatter.w > 0.0 && surface.metallic < 1.0 {
        profile = engine_diffusion(surface.normal, material.scatter, material.scatter_tint,
            select(material.slab.x, material.slab.x * red, material.slab.y > 0.5));
    }
    let layers = EngineLayers(material.coat.xy, material.sheen);
    let point = EngineLightPoint(surface, world, v, material.options.w > 0.5, profile, layers);
    return engine_direct_at(point, frag, sun);
}

#import engine::mesh_maps
#import engine::glass

fn engine_alpha_cutoff() -> f32 { return material.slab.z; }
