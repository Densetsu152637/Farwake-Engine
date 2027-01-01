#import engine::lighting

// Separate packed RGBA16F and Depth32F planes. No live attachment is sampled.
@group(2) @binding(3) var<storage, read> engine_opaque_words: array<u32>;

fn engine_opaque_snapshot(frag: vec3<f32>, exit_world: vec3<f32>) -> vec4<f32> {
    // A single dummy word requests the ordinary blending fallback.
    if arrayLength(&engine_opaque_words) <= 1u { return vec4<f32>(0.0); }
    let size = vec2<u32>(engine_view.render_size.xy);
    let color_stride = ((2u * size.x + 63u) / 64u) * 64u;
    let depth_stride = ((size.x + 63u) / 64u) * 64u;
    var pixel = vec2<u32>(frag.xy);
    let clip = engine_view.clip_from_world * vec4<f32>(exit_world, 1.0);
    if clip.w > 0.000001 && clip.z >= 0.0 && clip.z <= clip.w {
        let uv = (clip.xy / clip.w) * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
        if all(uv >= vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)) {
            let candidate = min(vec2<u32>(uv * vec2<f32>(size)), size - 1u);
            let index = size.y * color_stride + candidate.y * depth_stride + candidate.x;
            // An opaque object in front of the slab cannot be behind it.
            // The private glass background exists only under visible water.
            if bitcast<f32>(engine_opaque_words[index]) >= frag.z
                && (!engine_refracting() || engine_surface_word(vec2<i32>(candidate), 0) != 0u) {
                pixel = candidate;
            }
        }
    }
    let index = pixel.y * color_stride + 2u * pixel.x;
    let rg = unpack2x16float(engine_opaque_words[index]);
    let ba = unpack2x16float(engine_opaque_words[index + 1u]);
    return vec4<f32>(rg, ba.x, 1.0);
}
