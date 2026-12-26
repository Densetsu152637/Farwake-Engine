// Built-in motion prepass: rasterize with the jittered matrix, output
// current-to-previous motion in render pixels (y down) from unjittered
// positions. Custom draws can supply their displaced local stream.
#import engine::mesh
#import engine::cutout

struct Output {
    @builtin(position) position: vec4<f32>,
    @location(2) uv_alpha: vec3<f32>,
    @location(0) current: vec4<f32>,
    @location(1) previous: vec4<f32>,
}

fn project(vertex: EngineVertex, instance: u32, previous: vec3<f32>) -> Output {
    var out: Output;
    out.uv_alpha = vec3<f32>(vertex.uv, vertex.color.a);
    let p = vec4<f32>(vertex.position, 1.0);
    let world = engine_world_from_local(instance) * p;
    out.position = engine_view.clip_from_world * world;
    out.current = engine_view.unjittered_clip_from_world * world;
    let prior = engine_previous_world_from_local(instance) * vec4<f32>(previous, 1.0);
    out.previous = engine_view.previous_clip_from_world * prior;
    return out;
}

@vertex fn vs_main(vertex: EngineVertex, @builtin(instance_index) instance: u32) -> Output {
    return project(vertex, instance, vertex.position);
}

@vertex fn vs_deformed(vertex: EngineVertex, @builtin(instance_index) instance: u32,
                       @location(4) previous: vec3<f32>) -> Output {
    return project(vertex, instance, previous);
}

@vertex fn vs_reset(vertex: EngineVertex, @builtin(instance_index) instance: u32) -> Output {
    var out = project(vertex, instance, vertex.position);
    out.previous = out.current;
    return out;
}

fn shade(input: Output) -> vec4<f32> {
    var delta = vec2<f32>(0.0);
    if input.current.w > 0.000001 && input.previous.w > 0.000001 {
        let current = input.current.xy / input.current.w;
        let previous = input.previous.xy / input.previous.w;
        delta = (previous - current) * vec2<f32>(0.5, -0.5) * engine_view.render_size.xy;
    }
    return vec4<f32>(delta, 0.0, 1.0);
}

@fragment fn fs_main(input: Output) -> @location(0) vec4<f32> {
    return shade(input);
}

@fragment fn fs_masked(input: Output) -> @location(0) vec4<f32> {
    let result = shade(input);
    require_coverage(input.uv_alpha);
    return result;
}
