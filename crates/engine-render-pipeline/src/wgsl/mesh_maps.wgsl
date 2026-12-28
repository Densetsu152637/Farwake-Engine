// Independent immutable RGBA8 maps without extra sampled texture slots.
struct EngineMap {
    width: u32,
    height: u32,
    pixels: array<u32>,
}
@group(1) @binding(9) var<storage, read> engine_emissive_map: EngineMap;
@group(1) @binding(10) var<storage, read> engine_occlusion_map: EngineMap;

fn engine_map_index(uv: vec2<f32>, size: vec2<u32>) -> u32 {
    let xy = min(vec2<u32>(saturate(uv) * vec2<f32>(size)), size - 1u);
    return xy.y * size.x + xy.x;
}

fn engine_emission(uv: vec2<f32>) -> vec3<f32> {
    if material.slab.w == 0.0 { return material.emission.rgb; }
    let index = engine_map_index(uv, vec2<u32>(engine_emissive_map.width, engine_emissive_map.height));
    let srgb = unpack4x8unorm(engine_emissive_map.pixels[index]).rgb;
    let linear = select(pow((srgb + 0.055) / 1.055, vec3<f32>(2.4)),
                        srgb / 12.92, srgb <= vec3<f32>(0.04045));
    return material.emission.rgb * linear;
}

fn engine_occlusion(uv: vec2<f32>) -> f32 {
    if material.emission.w == 0.0 { return 1.0; }
    let index = engine_map_index(uv, vec2<u32>(engine_occlusion_map.width, engine_occlusion_map.height));
    let red = unpack4x8unorm(engine_occlusion_map.pixels[index]).r;
    return mix(1.0, red, material.emission.w);
}
