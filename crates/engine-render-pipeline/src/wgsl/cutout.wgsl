// Read the existing mesh material arena. Binding 1 is occupied by the
// shadow index in the shadow layout, so the coverage inputs share group 2.
struct CutoutMaterial {
    tint: vec4<f32>,
    options: vec4<f32>,
    scatter: vec4<f32>,
    scatter_tint: vec4<f32>,
    slab: vec4<f32>,
}
@group(2) @binding(0) var<uniform> cutout: CutoutMaterial;
@group(2) @binding(1) var base: texture_2d<f32>;
@group(2) @binding(2) var base_sampler: sampler;

fn require_coverage(uv_alpha: vec3<f32>) {
    let opacity = textureSample(base, base_sampler, uv_alpha.xy).a * uv_alpha.z * cutout.tint.a;
    if opacity < cutout.slab.z { discard; }
}
