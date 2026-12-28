// engine::mesh - engine vertex layout and per-instance data of meshes drawn
// by the built-in mesh path (group 3).
#import engine::view

struct EngineVertex {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    // Zero when the mesh has no authored normals.
    @location(3) normal: vec3<f32>,
}

struct EngineInstance {
    world_from_local: mat4x4<f32>,
    // Inverse transpose of world_from_local.
    normal_from_local: mat4x4<f32>,
    // Last frame's transform (equal after a history reset or for new draws).
    previous_world_from_local: mat4x4<f32>,
    // x: 32-bit hash of the draw id (picking). yzw: the lightmap binding read by
    // the built-in lit material (y: bit 0 enabled, bit 1 add instead of replace;
    // z: atlas scale and w: atlas offset, each as pack2x16unorm). Zero = none.
    // The high 16 bits of y are the weight of the local probe environment as a
    // unorm16. Custom materials must not repurpose them; copies of this record
    // (Hi-Z compaction) move all 208 bytes unchanged.
    params: vec4<u32>,
}

@group(3) @binding(0) var<storage, read> engine_instances: array<EngineInstance>;

// Probe weights of the drawn instance for the indirect material helpers: x
// global, y local, z 1 when set. The built-in lit fragment stage sets it; while
// unset (custom materials) the helpers read the material's weights.
var<private> engine_instance_probe: vec3<f32>;

fn engine_instance_probe_weights(instance: u32) -> vec2<f32> {
    let local = f32(engine_instances[instance].params.y >> 16u) / 65535.0;
    return vec2<f32>(1.0 - local, local);
}

fn engine_world_from_local(instance: u32) -> mat4x4<f32> {
    return engine_instances[instance].world_from_local;
}

fn engine_normal_from_local(instance: u32) -> mat4x4<f32> {
    return engine_instances[instance].normal_from_local;
}

fn engine_previous_world_from_local(instance: u32) -> mat4x4<f32> {
    return engine_instances[instance].previous_world_from_local;
}

fn engine_lightmap_flags(instance: u32) -> u32 {
    return engine_instances[instance].params.y & 0xffffu;
}

// Atlas region of the instance's lightmap: uv = uv2 * scale + offset.
fn engine_lightmap_uv(instance: u32, uv2: vec2<f32>) -> vec2<f32> {
    let params = engine_instances[instance].params;
    return uv2 * unpack2x16unorm(params.z) + unpack2x16unorm(params.w);
}
