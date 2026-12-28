// Convert the unfilterable running mean into the post chain's linear HDR input.
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba16float, write>;

fn texel(p: vec2i, last: vec2i) -> vec3f {
    return textureLoad(src, clamp(p,vec2i(0),last),0).rgb;
}

@compute @workgroup_size(8,8)
fn resolve(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(dst);
    if any(id.xy >= size) { return; }
    let extent = textureDimensions(src);
    let pos = (vec2f(id.xy)+0.5) * vec2f(extent) / vec2f(size) - 0.5;
    let p = vec2i(floor(pos));
    let f = fract(pos);
    let last = vec2i(extent)-1;
    let a = mix(texel(p,last),texel(p+vec2i(1,0),last),f.x);
    let b = mix(texel(p+vec2i(0,1),last),texel(p+vec2i(1,1),last),f.x);
    textureStore(dst,id.xy,vec4f(clamp(mix(a,b,f.y),vec3f(0),vec3f(65504)),1.0));
}
