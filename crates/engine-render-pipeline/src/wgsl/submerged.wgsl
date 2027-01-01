// Private transparent replay. Ordinary groups have two decal layers and
// return immediately. No extra texture, buffer binding or bind group is used.
#import engine::fog
#import engine::water_box

// The private binding 4 has exactly the ordinary 64-byte cluster header
// and 16 * 9 * 24 counts, followed by RefractionBox records of 20 words.
// All accesses below are relative to the first count, after the header.
fn engine_replay_vec4(i: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(vec4<u32>(
        engine_clusters.counts[i], engine_clusters.counts[i + 1u],
        engine_clusters.counts[i + 2u], engine_clusters.counts[i + 3u]));
}

fn engine_replay_dry_length(tag: u32, a: vec3<f32>, b: vec3<f32>, path: f32) -> f32 {
    let count = tag & 15u;
    if count == 0u { return 0.0; }
    let first = tag >> 4u;
    let dims = engine_clusters.dims.xyz;
    let base = dims.x * dims.y * dims.z;
    let end = first + count;
    if count > 8u || end > 512u || base != 3456u ||
            base + 20u * end > arrayLength(&engine_clusters.counts) {
        return 0.0;
    }
    var fraction = 0.0;
    for (var i = first; i < end; i++) {
        let word = base + 20u * i;
        let transform = mat4x4<f32>(
            engine_replay_vec4(word), engine_replay_vec4(word + 4u),
            engine_replay_vec4(word + 8u), engine_replay_vec4(word + 12u));
        let half_size = engine_replay_vec4(word + 16u).xyz;
        fraction += engine_box_fraction(a, b, transform, half_size);
    }
    return min(fraction, 1.0) * path;
}

// Filter after all derivatives and implicit texture samples. Opaque depth
// bounds the far end. Equality at the near end belongs to the ordinary draw.
fn engine_replay_color(color: vec4<f32>, frag: vec3<f32>, coverage: f32) -> vec4<f32> {
    if !engine_refracting() { return color; }
    let texel = vec2<i32>(frag.xy);
    let word = engine_surface_word(texel, 0);
    let surface = bitcast<f32>(word - 1u);
    if word == 0u || frag.z <= surface { discard; }
    let blue = engine_surface_word(texel, 2);
    let tag = blue >> 16u;
    let ndc = (frag.xy * engine_view.render_size.zw) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let start = engine_view.world_from_clip * vec4<f32>(ndc, surface, 1.0);
    let finish = engine_view.world_from_clip * vec4<f32>(ndc, frag.z, 1.0);
    let a = start.xyz / max(abs(start.w), 1e-8);
    let b = finish.xyz / max(abs(finish.w), 1e-8);
    let path = distance(a, b);
    var rgb = color.rgb;
    if tag == 0xffffu {
        // Beyond a back face the ray travels in air. The glass snapshot
        // already includes this air for the transmitted part of the light.
        if engine_fog_is_beyond_water() && path > 0.0 {
            let air = engine_fog_path(a, (b - a) / path, vec2<f32>(path));
            rgb = rgb * air.a + air.rgb * coverage * (vec3<f32>(1.0) - engine_water_through);
        }
    } else {
        let sigma = vec3<f32>(unpack2x16float(engine_surface_word(texel, 1)),
                              unpack2x16float(blue & 0xffffu).x);
        let wet = max(path - engine_replay_dry_length(tag, a, b, path), 0.0);
        rgb *= exp(-sigma * wet);
    }
    return vec4<f32>(rgb + engine_water_transmission, color.a);
}

// Mesh programs return straight alpha. Particles pass premultiplied coverage instead.
fn engine_submerged(color: vec4<f32>, frag: vec3<f32>) -> vec4<f32> {
    return engine_replay_color(color, frag, 1.0);
}
