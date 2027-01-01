// world.water.underwater: when the view's camera is below a water surface, every pixel is
// fogged by the distance to what it shows: mix(fog, scene * exp(-absorption d), exp(-density d)),
// matching engine_water::Underwater::fog_factor. The uncut water surface limits the private
// depth copy, including rays that leave a dry hull through an opening. What is
// seen through it is fogged by the water up to the surface only; water.wgsl has already
// applied the fog of the air beyond it.
#import engine::view
#import engine::fullscreen

struct Fog {
    // rgb fog colour, w density per metre.
    color_density: vec4<f32>,
    // rgb absorption per metre.
    absorption: vec4<f32>,
}

@group(1) @binding(0) var<uniform> fog: Fog;
@group(1) @binding(1) var scene_color: texture_2d<f32>;
@group(1) @binding(2) var scene_depth: texture_depth_2d;
@group(1) @binding(3) var<uniform> effects: Effects;

@vertex fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return engine_fullscreen_position(index);
}

@fragment fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(position.xy);
    let color = textureLoad(scene_color, texel, 0);
    let depth = textureLoad(scene_depth, texel, 0);
    let size = vec2<f32>(textureDimensions(scene_depth));
    let uv = position.xy / size;
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let p = engine_view.world_from_clip * vec4<f32>(ndc, depth, 1.0);
    var camera = engine_camera_position();
    if engine_view.clip_from_view[3][3] > 0.5 {
        // An orthographic ray starts on the camera plane at this pixel.
        let eye = engine_view.view_from_clip * vec4<f32>(ndc, 0.0, 1.0);
        camera = (engine_view.world_from_view * vec4<f32>(eye.xy / eye.w, 0.0, 1.0)).xyz;
    }
    // Keep the homogeneous sky direction even for an infinite far plane.
    let ray = p.xyz - camera * p.w;
    var distance_to = select(length(ray) / max(abs(p.w), 1e-8), 10000.0, depth >= 1.0);
    // The path through exclusion volumes holds no water.
    if effects.flags.x > 0.0 {
        let end = camera + ray * (distance_to / max(length(ray), 1e-8));
        distance_to = max(distance_to - excluded_length(camera, end), 0.0);
        if distance_to < 1e-5 { return color; }
    }
    let clear = exp(-fog.color_density.w * distance_to);
    let absorbed = color.rgb * exp(-fog.absorption.xyz * distance_to);
    return vec4<f32>(mix(fog.color_density.rgb, absorbed, clear), 1.0);
}
