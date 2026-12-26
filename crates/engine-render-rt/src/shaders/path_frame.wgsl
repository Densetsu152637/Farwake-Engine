struct PtParams {
    inv_view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    // width, height, frames already accumulated, max bounces
    a: vec4<u32>,
    // rr_start, seed, instance mask, material count
    b: vec4<u32>,
    // x: t_max, y: jitter (0 or 1), z: ray offset scale
    c: vec4<f32>,
}

@group(1) @binding(0) var pt_previous: texture_2d<f32>;
@group(1) @binding(1) var pt_output: texture_storage_2d<rgba32float, write>;
@group(1) @binding(3) var<uniform> pt_params: PtParams;
// [0]: samples discarded because they were not finite.
@group(1) @binding(4) var<storage, read_write> pt_stats: array<atomic<u32>, 4>;

@compute @workgroup_size(8, 8)
fn path_trace(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = pt_params.a.xy;
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let frame = pt_params.a.z;
    rt_seed(id.xy, size.x, frame, pt_params.b.y);
    var jitter = vec2<f32>(0.5);
    if pt_params.c.y > 0.5 {
        jitter = vec2<f32>(rt_rand(), rt_rand());
    }
    let pixel = vec2<f32>(id.xy) + jitter;
    let ndc = vec2<f32>(pixel.x / f32(size.x) * 2.0 - 1.0, 1.0 - pixel.y / f32(size.y) * 2.0);
    let far = pt_params.inv_view_proj * vec4<f32>(ndc, 0.5, 1.0);
    let eye = pt_params.eye.xyz;
    let dir = normalize(far.xyz / far.w - eye);
    var sample = pt_radiance(eye, dir);
    let finite = rt_all_finite(sample);
    var previous = vec4<f32>(0.0);
    if frame > 0u {
        previous = textureLoad(pt_previous, vec2<i32>(id.xy), 0);
    }
    if !finite {
        atomicAdd(&pt_stats[0], 1u);
        sample = previous.xyz;
    }
    let count = f32(frame + 1u);
    let mean = previous.xyz + (sample - previous.xyz) / count;
    textureStore(pt_output, id.xy, vec4<f32>(mean, count));
}
