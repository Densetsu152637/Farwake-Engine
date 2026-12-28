// world.water: displaced water surfaces with Fresnel sky/sun reflection, screen-space
// refraction of the HDR scene, depth-based absorption and crest/shoreline foam. The vertex
// stage mirrors engine_water (GerstnerSet::evaluate and OceanFrame::texel_at) so the GPU
// surface matches the CPU queries.
//
// The fog of the view (engine::fog) lies in the air only. From above it is applied to the
// finished surface by the distance to it, and taken off the refracted scene first, which
// engine.fog had fogged as if no water were in between. The clouds in front of the
// surface are treated the same way. From below, with the camera under
// water, it is applied to the refracted scene by the path beyond the surface.
#import engine::view
#import engine::lighting
#import engine::fog

struct WaterUniform {
    world_from_local: mat4x4<f32>,
    // xy half extent, z grid cells per side, w wave model (0 flat, 1 Gerstner, 2 ocean).
    params: vec4<f32>,
    // x: wave time; y: Gerstner wave count; z: ocean patch length; w: ocean grid side.
    params2: vec4<f32>,
    // rgb shallow colour, w refraction strength.
    shallow: vec4<f32>,
    // rgb deep colour, w roughness.
    deep: vec4<f32>,
    // rgb absorption per metre, w crest foam threshold.
    absorption: vec4<f32>,
    // rgb foam colour, w foam intensity.
    foam: vec4<f32>,
    // rgb fog colour, w fog density.
    fog: vec4<f32>,
    // x shore foam depth, y per-vertex shore texture, z river ribbon.
    shore: vec4<f32>,
    // Gerstner: [dir.x, dir.z, k, omega] and [amplitude, chop, phase, 0].
    waves_a: array<vec4<f32>, 16>,
    waves_b: array<vec4<f32>, 16>,
}

@group(1) @binding(0) var<uniform> water: WaterUniform;
// Ocean frame: (dx, h, dz, Jacobian determinant) and (normal, 0), one texel per grid sample.
// River FFT frames carry (dx, h, dz, dxz) and (hx, hz, dxx, dzz) for the inverse map.
@group(1) @binding(1) var ocean_displacement: texture_2d<f32>;
@group(1) @binding(2) var ocean_normal: texture_2d<f32>;
// Per grid vertex (amplitude factor, shoreline foam).
@group(1) @binding(3) var shore_grid: texture_2d<f32>;
// Copies of the HDR scene colour and depth taken before the water pass.
@group(1) @binding(4) var scene_color: texture_2d<f32>;
@group(1) @binding(5) var scene_depth: texture_depth_2d;
@group(1) @binding(6) var linear_clamp: sampler;
@group(1) @binding(7) var<uniform> effects: Effects;
// The interaction grid: (height, foam, deep foam, 0) per sample.
@group(1) @binding(8) var interaction: texture_2d<f32>;
// Premultiplied submerged meshes and particles. A transparent 1x1 placeholder
// keeps the ordinary opaque-only path free of additional render-size targets.
@group(1) @binding(9) var submerged: texture_2d<f32>;
@group(2) @binding(0) var<uniform> shadow_index: vec4<u32>;

struct Output {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) foam: f32,
}

struct Displaced {
    offset: vec3<f32>,
    normal: vec3<f32>,
    det: f32,
    jac: vec3<f32>, // Symmetric displacement derivatives (dxx, dxz, dzz).
}

fn displaced_normal(jx: vec2<f32>, jz: vec2<f32>, slope: vec2<f32>) -> vec3<f32> {
    let tx = vec3<f32>(1.0 + jx.x, slope.x, jx.y);
    let tz = vec3<f32>(jz.x, slope.y, 1.0 + jz.y);
    let n = cross(tz, tx);
    if dot(n, n) < 1.0e-20 {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    return normalize(n);
}

fn gerstner(x0: vec2<f32>, scale: f32) -> Displaced {
    var offset = vec3<f32>(0.0);
    var jx = vec2<f32>(0.0);
    var jz = vec2<f32>(0.0);
    var slope = vec2<f32>(0.0);
    let t = water.params2.x;
    let count = u32(water.params2.y);
    for (var i = 0u; i < count; i++) {
        let a4 = water.waves_a[i];
        let b4 = water.waves_b[i];
        let d = a4.xy;
        let k = a4.z;
        let theta = k * dot(d, x0) - a4.w * t + b4.z;
        let s = sin(theta);
        let c = cos(theta);
        let a = b4.x * scale;
        let q = b4.y * scale;
        offset += vec3<f32>(q * d.x * c, a * s, q * d.y * c);
        let j = -q * k * s;
        jx += vec2<f32>(j * d.x * d.x, j * d.x * d.y);
        jz += vec2<f32>(j * d.x * d.y, j * d.y * d.y);
        slope += a * k * c * d;
    }
    var out: Displaced;
    out.offset = offset;
    out.normal = displaced_normal(jx, jz, slope);
    out.det = (1.0 + jx.x) * (1.0 + jz.y) - jz.x * jx.y;
    out.jac = vec3<f32>(jx.x, jx.y, jz.y);
    return out;
}

fn ocean_texel(tex: texture_2d<f32>, c: vec2<i32>) -> vec4<f32> {
    let n = i32(water.params2.w);
    return textureLoad(tex, ((c % n) + n) % n, 0);
}

// Periodic bilinear lookup at rest position x0 (like OceanFrame::texel_at).
fn ocean_sample(tex: texture_2d<f32>, x0: vec2<f32>) -> vec4<f32> {
    let g = x0 * (water.params2.w / water.params2.z);
    let base = floor(g);
    let f = g - base;
    let c = vec2<i32>(base);
    let top = mix(ocean_texel(tex, c), ocean_texel(tex, c + vec2<i32>(1, 0)), f.x);
    let bottom = mix(ocean_texel(tex, c + vec2<i32>(0, 1)), ocean_texel(tex, c + vec2<i32>(1, 1)), f.x);
    return mix(top, bottom, f.y);
}

// Like OceanFrame::texel_at, interpolate the derivatives before computing
// the determinant and normal. The channel layout comes from sync_ocean.
fn river_at(rest: vec2<f32>, mode: u32) -> Displaced {
    if mode == 1u {
        return gerstner(rest, 1.0);
    }
    let h = ocean_sample(ocean_displacement, rest);
    let g = ocean_sample(ocean_normal, rest);
    var d: Displaced;
    d.offset = h.xyz;
    d.jac = vec3<f32>(g.z, h.w, g.w);
    d.det = (1.0 + g.z) * (1.0 + g.w) - h.w * h.w;
    d.normal = displaced_normal(vec2<f32>(g.z, h.w), vec2<f32>(h.w, g.w), g.xy);
    return d;
}

// Match engine_water::invert_horizontal. The bank and channel elevation
// belong to the final XZ. Find the wave rest point mapping to that XZ.
fn river_wave(at: vec2<f32>, mode: u32) -> Displaced {
    var x = at;
    var wave = river_at(x, mode);
    var residual = x + wave.offset.xz - at;
    var best = wave;
    var best_distance = length(residual);
    for (var i = 0u; i < 16u; i++) {
        if best_distance <= 1.0e-4 {
            break;
        }
        let newton = abs(wave.det) > 1.0e-3;
        var next = x - residual;
        if newton {
            let j = wave.jac;
            let adjugate = mat2x2<f32>(vec2<f32>(1.0 + j.z, -j.y), vec2<f32>(-j.y, 1.0 + j.x));
            next = x - (adjugate * (1.0 / wave.det)) * residual;
        }
        var trial = river_at(next, mode);
        var r = next + trial.offset.xz - at;
        // Fall back to the fixed-point step on a singular or uphill map.
        if newton && !(length(r) < length(residual)) {
            next = x - residual;
            trial = river_at(next, mode);
            r = next + trial.offset.xz - at;
        }
        let distance_left = length(r);
        if !(distance_left < 3.4e38) {
            break;
        }
        x = next;
        wave = trial;
        residual = r;
        if distance_left < best_distance {
            best_distance = distance_left;
            best = wave;
        }
    }
    return best;
}

fn crest_foam(det: f32) -> f32 {
    let threshold = water.absorption.w;
    if threshold <= 0.0 {
        return select(0.0, 1.0, det <= 0.0);
    }
    return clamp((threshold - det) / threshold, 0.0, 1.0);
}

// Camera-relative offset of grid coordinate u in -1..1 (engine_water::LodGrid::offset).
fn lod_offset(u: vec2<f32>) -> vec2<f32> {
    let far = max(effects.lod.y - effects.lod.x, 0.0);
    let u2 = u * u;
    return u * effects.lod.x + sign(u) * far * u2 * u2 * u2;
}

// Bilinear interaction sample at water-local p, zero outside the grid
// (engine_water::InteractionField::sample).
fn field_sample(p: vec2<f32>) -> vec4<f32> {
    let n = effects.field_info.x;
    if n < 1.0 {
        return vec4<f32>(0.0);
    }
    let cells = (p - effects.field.xy) / effects.field.zw * n;
    if any(cells < vec2<f32>(0.0)) || any(cells > vec2<f32>(n)) {
        return vec4<f32>(0.0);
    }
    let at = clamp(cells - vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(n - 1.0));
    let base = floor(at);
    let f = at - base;
    let c = vec2<i32>(base);
    let last = vec2<i32>(i32(n) - 1);
    let top = mix(textureLoad(interaction, c, 0), textureLoad(interaction, min(c + vec2<i32>(1, 0), last), 0), f.x);
    let bottom = mix(textureLoad(interaction, min(c + vec2<i32>(0, 1), last), 0), textureLoad(interaction, min(c + vec2<i32>(1, 1), last), 0), f.x);
    return mix(top, bottom, f.y);
}

// position: unit grid vertex (x, z in 0..1) or, for rivers, the local ribbon vertex.
// `follow`: draw the camera-centred level-of-detail grid when the body has one.
fn water_output(position: vec3<f32>, follow: bool) -> Output {
    let mode = u32(water.params.w);
    // A ribbon supplies the river's channel elevation and final XZ directly.
    let ribbon = water.shore.z > 0.5;
    var local = position;
    var x0 = position.xz;
    var scale = 1.0;
    var shore_foam = 0.0;
    if !ribbon {
        let half = water.params.xy;
        x0 = -half + 2.0 * half * position.xz;
        let lod = follow && effects.lod.y > 0.0;
        if lod {
            let camera = (effects.local_from_world * vec4<f32>(engine_camera_position(), 1.0)).xz;
            let snap = effects.lod.z;
            x0 = floor(camera / snap + vec2<f32>(0.5)) * snap + lod_offset(position.xz * 2.0 - vec2<f32>(1.0));
            // Waves the coarse cells cannot resolve flatten out with distance.
            scale = 1.0 - smoothstep(effects.lod.x * 2.0, effects.lod.x * 8.0, distance(x0, camera));
        } else if water.shore.y > 0.5 {
            let cell = vec2<i32>(round(position.xz * water.params.z));
            let s = textureLoad(shore_grid, cell, 0).xy;
            scale = s.x;
            shore_foam = s.y;
        }
        local = vec3<f32>(x0.x, 0.0, x0.y);
    }
    var d: Displaced;
    d.offset = vec3<f32>(0.0);
    d.normal = vec3<f32>(0.0, 1.0, 0.0);
    d.det = 1.0;
    if ribbon && mode != 0u {
        d = river_wave(x0, mode);
        d.offset = vec3<f32>(0.0, d.offset.y, 0.0);
    } else if mode == 1u {
        d = gerstner(x0, scale);
    } else if mode == 2u {
        let t = ocean_sample(ocean_displacement, x0);
        d.offset = t.xyz * scale;
        d.det = 1.0 + (t.w - 1.0) * scale;
        let n = ocean_sample(ocean_normal, x0).xyz;
        d.normal = normalize(mix(vec3<f32>(0.0, 1.0, 0.0), n, scale));
    }
    local += d.offset;
    var normal = d.normal;
    let foam = max(crest_foam(d.det), shore_foam);
    if effects.field_info.x > 0.0 {
        // Ripples, wakes and deformers raise the surface and tilt its normal.
        let at = local.xz;
        let cell = effects.field.zw / effects.field_info.x;
        local.y += field_sample(at).x;
        let dx = field_sample(at + vec2<f32>(cell.x, 0.0)).x - field_sample(at - vec2<f32>(cell.x, 0.0)).x;
        let dz = field_sample(at + vec2<f32>(0.0, cell.y)).x - field_sample(at - vec2<f32>(0.0, cell.y)).x;
        normal = normalize(normal - vec3<f32>(dx / (2.0 * cell.x), 0.0, dz / (2.0 * cell.y)));
    }
    let world = water.world_from_local * vec4<f32>(local, 1.0);
    var out: Output;
    out.position = engine_view.clip_from_world * world;
    out.world = world.xyz;
    out.normal = normalize((water.world_from_local * vec4<f32>(normal, 0.0)).xyz);
    out.foam = foam;
    // Keep coverage beyond the far plane. The fragment shader resolves the true
    // depth across triangles straddling it, where interpolating clamped Z would
    // pull the horizon in front of visible geometry.
    if follow && effects.lod.y > 0.0 && out.position.w > 0.0 {
        out.position.z = min(out.position.z, out.position.w);
    }
    return out;
}

@vertex fn vs_main(@location(0) position: vec3<f32>) -> Output {
    return water_output(position, true);
}

@vertex fn vs_shadow(@location(0) position: vec3<f32>) -> Output {
    var out = water_output(position, false);
    out.position = engine_shadows[shadow_index.x].clip_from_world * vec4<f32>(out.world, 1.0);
    return out;
}

@fragment fn fs_shadow(input: Output) {
    // The surface removed by an exclusion volume casts no shadow either.
    if excluded(input.world) {
        discard;
    }
}

fn surface_depth(input: Output) -> f32 {
    if effects.lod.y > 0.0 {
        let clip = engine_view.clip_from_world * vec4<f32>(input.world, 1.0);
        return clamp(clip.z / clip.w, 0.0, 1.0);
    }
    return input.position.z;
}

// Reconstruct the actual water exit in the fog pass even in a dry opening.
@fragment fn fs_uncut_depth(input: Output) -> @builtin(frag_depth) f32 {
    return surface_depth(input);
}

struct Separator {
    @builtin(frag_depth) surface: f32,
    @location(0) depth: vec4<f32>,
    @location(1) absorption_rg: vec4<f32>,
    @location(2) absorption_b: vec4<f32>,
}

// Three RGBA8 planes occupy a single array binding in the private transparent
// view. Preserve all Depth32Float bits for the complementary fragment tests.
// Zero encodes a hole in the surface, including a hull or a cave.
@fragment fn fs_separator(input: Output, @builtin(front_facing) front: bool) -> Separator {
    return mark_surface(input, front);
}

fn mark_surface(input: Output, front: bool) -> Separator {
    if excluded(input.world) { discard; }
    let depth = surface_depth(input);
    let word = bitcast<u32>(depth) + 1u;
    // From below the surface the transmitted layer is in air. The underwater
    // pass handles the path from the camera to the interface.
    let sigma = min(water.absorption.rgb, vec3<f32>(65504.0));
    // High half of the blue plane: four count bits, twelve offset bits.
    // A back face carries the air marker even when absorption is zero.
    let boxes = (u32(effects.flags.w) << 4u) | u32(effects.flags.x);
    let tag = select(0xffffu, boxes, front);
    let blue = pack2x16float(vec2<f32>(sigma.b, 0.0)) | (tag << 16u);
    return Separator(
        depth,
        unpack4x8unorm(word),
        unpack4x8unorm(pack2x16float(sigma.rg)),
        unpack4x8unorm(blue)
    );
}

fn world_at(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let p = engine_view.world_from_clip * vec4<f32>(ndc, depth, 1.0);
    return p.xyz / p.w;
}

fn depth_at(uv: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(scene_depth));
    let texel = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - vec2<i32>(1));
    return textureLoad(scene_depth, texel, 0);
}

// Largest gain when the fog behind the surface is taken off the refracted scene: the
// scene colour has 11 bits per channel, and dense fog leaves few of them to the scene.
const FOG_REMOVAL_GAIN: f32 = 8.0;
const MAX_RADIANCE: f32 = 60000.0;

// The scene colour at render pixel `frag` and scene depth `depth` without the fog and
// clouds that engine.fog and engine.clouds put in front of it. `in_front` is their
// transmittance in front of the surface, which will dim the result again.
fn without_scene_fog(scene: vec3<f32>, frag: vec2<f32>, depth: f32, in_front: f32) -> vec3<f32> {
    let fog = engine_media_in_front_of_scene(frag, depth);
    let transmittance = max(max(fog.a, in_front / FOG_REMOVAL_GAIN), 1.0e-6);
    return min(max(scene - fog.rgb, vec3<f32>(0.0)) / transmittance, vec3<f32>(MAX_RADIANCE));
}

// Screen-space trace of the reflected ray through the opaque scene's depth: rgb of the
// hit, a = 1; a = 0 where it leaves the screen or finds nothing.
fn traced_reflection(origin: vec3<f32>, direction: vec3<f32>) -> vec4<f32> {
    let camera = engine_camera_position();
    var step_length = 0.25;
    var travelled = step_length;
    for (var i = 0u; i < 48u; i++) {
        let p = origin + direction * travelled;
        let clip = engine_view.clip_from_world * vec4<f32>(p, 1.0);
        if clip.w <= 0.0 {
            break;
        }
        let uv = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
        if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
            break;
        }
        let depth = depth_at(uv);
        if depth < 1.0 {
            let behind = distance(camera, p) - distance(camera, world_at(uv, depth));
            if behind > 0.0 && behind < max(step_length * 2.0, 0.5) {
                return vec4<f32>(textureSampleLevel(scene_color, linear_clamp, uv, 0.0).rgb, 1.0);
            }
        }
        step_length *= 1.12;
        travelled += step_length;
    }
    return vec4<f32>(0.0);
}

// Every tap with nonzero filter weight must be behind the surface. Window
// depth also orders parallel rays correctly in an orthographic camera.
fn blocked_tap(uv: vec2<f32>, depth: f32) -> bool {
    let size = textureDimensions(scene_depth);
    let centre = uv * vec2<f32>(size) - vec2<f32>(0.5);
    let lower = vec2<i32>(floor(centre));
    let upper = vec2<i32>(ceil(centre));
    let last = vec2<i32>(size) - vec2<i32>(1);
    for (var y = lower.y; y <= upper.y; y++) {
        for (var x = lower.x; x <= upper.x; x++) {
            let pixel = clamp(vec2<i32>(x, y), vec2<i32>(0), last);
            if textureLoad(scene_depth, pixel, 0) < depth { return true; }
        }
    }
    return false;
}

struct RefractedScene {
    uv: vec2<f32>,
    color: vec3<f32>,
    fog: vec4<f32>,
    behind: vec3<f32>,
    sky: bool,
    thickness: f32,
}

fn refracted_scene(input: Output, n: vec3<f32>, v: vec3<f32>, front: bool) -> RefractedScene {
    let size = vec2<f32>(textureDimensions(scene_depth));
    let uv = input.position.xy / size;
    // Reject both displaced layers together at a solid foreground edge.
    var suv = clamp(uv + n.xz * water.shallow.w * 0.05, vec2<f32>(0.0), vec2<f32>(1.0));
    if any(suv != uv) && blocked_tap(suv, surface_depth(input)) {
        suv = uv;
    }
    let depth = depth_at(suv);
    let behind = world_at(suv, depth);
    var scene = textureSampleLevel(scene_color, linear_clamp, suv, 0.0).rgb;
    let sky = depth >= 1.0;
    // A back face looks out into air. Only the later underwater pass
    // attenuates the wet segment between this surface and the camera.
    var thickness = 0.0;
    if front {
        thickness = 1000.0;
        if !sky {
            thickness = max(distance(behind, input.world) - excluded_length(input.world, behind), 0.0);
        }
    }
    let fog = engine_media_in_front_of(input.world, input.position.xy);
    if engine_fog_reaches_camera() || engine_clouds_exist() {
        scene = without_scene_fog(scene, suv * size, depth, fog.a);
    } else if !front && engine_fog_is_beyond_water() {
        var beyond = -v;
        var reach = engine_fog_sky_reach();
        if !sky {
            let air_distance = distance(behind, input.world);
            beyond = (behind - input.world) / max(air_distance, 1e-8);
            reach = vec2<f32>(air_distance);
        }
        let air = engine_fog_path(input.world, beyond, reach);
        scene = scene * air.a + air.rgb;
    }
    return RefractedScene(suv, scene, fog, behind, sky, thickness);
}

fn water_view(world: vec3<f32>) -> vec3<f32> {
    if engine_view.clip_from_view[3][3] > 0.5 { return engine_view.world_from_view[2].xyz; }
    return normalize(engine_camera_position() - world);
}

// Intersect the camera ray with the foam layer in water-local metres. Test
// the resulting point against both the real and refracted opaque depths.
fn deep_foam(input: Output, ray: vec3<f32>, uv: vec2<f32>, lit: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let local_ray = (effects.local_from_world * vec4<f32>(ray, 0.0)).xyz;
    if local_ray.y <= 1e-6 { return color; }
    let travel = effects.field_info.y / local_ray.y;
    let under = input.world - ray * travel;
    let clip = engine_view.clip_from_world * vec4<f32>(under, 1.0);
    let opaque = min(textureLoad(scene_depth, vec2<i32>(input.position.xy), 0), depth_at(uv));
    if clip.w <= 0.0 || clip.z >= opaque * clip.w || excluded(under) { return color; }
    let deep = field_sample((effects.local_from_world * vec4<f32>(under, 1.0)).xz).z;
    let path = max(travel - excluded_length(input.world, under), 0.0);
    let tint = exp(-water.absorption.xyz * path);
    return mix(color, water.foam.rgb * lit * tint, clamp(deep * water.foam.w * 0.8, 0.0, 1.0));
}

struct WaterLight {
    ambient: vec3<f32>,
    sun: vec3<f32>,
    to_sun: vec3<f32>,
    lit: vec3<f32>,
}

fn water_light() -> WaterLight {
    let ambient = engine_ambient();
    var sun = vec3<f32>(0.0);
    var to_sun = vec3<f32>(0.0, 1.0, 0.0);
    if engine_light_count() > 0u {
        let light = engine_light(0u);
        if light.kind == ENGINE_LIGHT_DIRECTIONAL {
            sun = light.color * light.intensity;
            to_sun = normalize(light.direction);
        }
    }
    let lit = ambient + sun * max(to_sun.y, 0.0);
    return WaterLight(ambient, sun, to_sun, lit);
}

fn transmitted_scene(scene: RefractedScene, v: vec3<f32>, light: WaterLight) -> vec3<f32> {
    let thickness = scene.thickness;
    let lit = light.lit;
    let sun = light.sun;
    let to_sun = light.to_sun;
    // Body colour: the scene behind attenuated by Beer-Lambert absorption, plus in-scattered
    // light that shifts from the shallow to the deep colour with thickness.
    let transmittance = exp(-water.absorption.xyz * thickness);
    let mean_t = (transmittance.x + transmittance.y + transmittance.z) / 3.0;
    let scatter = mix(water.shallow.rgb, water.deep.rgb, 1.0 - mean_t);
    var body = scene.color * transmittance + scatter * (1.0 - mean_t) * lit;
    if effects.flags.z > 0.0 {
        // Light scattered toward the eye: strongest looking toward the sun (Henyey-
        // Greenstein, g = 0.6), on top of the absorbed scene.
        let cos_sun = dot(-v, to_sun);
        let phase = 0.64 / pow(1.36 - 1.2 * cos_sun, 1.5);
        body += effects.flags.z * 0.25 * phase * water.shallow.rgb * sun * max(to_sun.y, 0.0)
            * (1.0 - mean_t);
    }
    return body;
}

struct GlassSeparator {
    @builtin(frag_depth) surface: f32,
    @location(0) depth: vec4<f32>,
    @location(1) absorption_rg: vec4<f32>,
    @location(2) absorption_b: vec4<f32>,
    @location(3) background: vec4<f32>,
}

// The glass ray needs the radiance arriving from the opaque scene. It has
// travelled all the water behind the pane. The final surface adds foreground
// air once and displaces the fully composited image, so use the straight UV.
@fragment fn fs_glass_separator(input: Output, @builtin(front_facing) front: bool) -> GlassSeparator {
    let mark = mark_surface(input, front);
    let v = water_view(input.world);
    let scene = refracted_scene(input, vec3<f32>(0.0), v, front);
    let background = transmitted_scene(scene, v, water_light());
    return GlassSeparator(mark.surface, mark.depth, mark.absorption_rg, mark.absorption_b,
        vec4<f32>(background, 1.0));
}

struct WaterPixel {
    @builtin(frag_depth) depth: f32,
    @location(0) color: vec4<f32>,
}

@fragment fn fs_main(input: Output, @builtin(front_facing) front: bool) -> WaterPixel {
    if excluded(input.world) {
        discard;
    }
    var n = normalize(input.normal);
    if !front {
        n = -n;
    }
    let v = water_view(input.world);
    let refracted = refracted_scene(input, n, v, front);
    let fog = refracted.fog;
    let sky = refracted.sky;
    let behind = refracted.behind;
    let light = water_light();
    let ambient = light.ambient;
    let sun = light.sun;
    let to_sun = light.to_sun;
    let lit = light.lit;
    var body = transmitted_scene(refracted, v, light);
    // Fresnel (Schlick, F0 = 0.02) reflection of the ambient sky and the sun highlight.
    let cos_v = clamp(dot(n, v), 0.0, 1.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - cos_v, 5.0);
    let r = reflect(-v, n);
    var sky_reflection = ambient * (1.0 + max(r.y, 0.0));
    let roughness = max(water.deep.w, 0.01);
    if effects.flags.y > 0.5 {
        if engine_sky.environment.x > 0.5 {
            sky_reflection = engine_sky_reflection(r, roughness);
        }
        let hit = traced_reflection(input.world, r);
        sky_reflection = mix(sky_reflection, hit.rgb, hit.a);
    }
    if all(textureDimensions(submerged) == textureDimensions(scene_color)) {
        // The same accepted UV as the opaque scene. Absorption for these draws
        // ends at each fragment, not at the floor or the sky behind it. An
        // additive particle contributes RGB even when the layer alpha is zero.
        let layer = textureSampleLevel(submerged, linear_clamp, refracted.uv, 0.0);
        body = layer.rgb + (1.0 - layer.a) * body;
    }
    let exponent = 2.0 / (roughness * roughness) - 2.0;
    let h = normalize(to_sun + v);
    let highlight = sun * pow(max(dot(n, h), 0.0), exponent) * (exponent + 8.0) / 25.1327
        * max(dot(n, to_sun), 0.0);
    var color = mix(body, sky_reflection, fresnel) + highlight * fresnel;
    if !front {
        // From below: the refracted world above, tinted by the water.
        color = body;
    }
    // Shoreline foam where the ground is close below the surface, plus vertex foam.
    let ground_depth = select(input.world.y - behind.y, 1000.0, sky || !front);
    let shore = 1.0 - smoothstep(0.0, max(water.shore.x, 0.001), ground_depth);
    var surface_foam = max(input.foam, shore);
    if effects.field_info.x > 0.0 {
        let local = (effects.local_from_world * vec4<f32>(input.world, 1.0)).xyz;
        surface_foam = max(surface_foam, field_sample(local.xz).y);
        if front {
            color = deep_foam(input, v, refracted.uv, lit, color);
        }
    }
    let foam = clamp(surface_foam * water.foam.w, 0.0, 1.0);
    color = mix(color, water.foam.rgb * lit, foam);
    return WaterPixel(surface_depth(input), vec4<f32>(color * fog.a + fog.rgb, 1.0));
}
