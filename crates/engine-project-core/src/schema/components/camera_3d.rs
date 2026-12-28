//! The `Camera3D` component: its registration and schema.
use crate::rendering3d::Camera3D;
use crate::schema::docs::{closed, version};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use serde_json::{Value, json};

impl Authored for Camera3D {
    const RANK: u16 = 10;
    const ORDER: u16 = 10;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "Camera3D",
            description: "Perspective or orthographic camera, right-handed Y-up and negative-Z forward. Active camera selection uses stable entity ID order. `upscaler` requests DLSS Super Resolution or the native temporal resolve and `frame_generation` DLSS Frame Generation; unsupported requests render natively with a reported reason. Optional `depth_of_field`, `motion_blur` and `spatial_aa` enable bounded native post effects unless `render_features` explicitly disables them. Optional `screen_space_reflections` enables bounded screen-space reflections of built-in lit materials (docs/rendering-ssr.md). Optional `atmosphere` adds a physically based sky, planet, sun disk and aerial perspective driven by the first directional light (docs/rendering-atmosphere.md). Optional `fog` adds height fog with wind-advected noise (docs/rendering-fog.md). Optional `clouds` adds a ray-marched volumetric cloud layer with self-shadowing and wind over sky and geometry (docs/rendering-clouds.md). Optional `decals` lists up to 64 world-space projected decals (docs/rendering-decals.md).",
            requires: &["Transform"],
            schema: closed(
                json!({"version":version(),"active":{"type":"boolean","default":true},"lighting":lighting_schema(),"upscaler":upscaler_schema(),"frame_generation":frame_generation_schema(),"depth_of_field":depth_of_field_schema(),"motion_blur":motion_blur_schema(),"spatial_aa":spatial_aa_schema(),"screen_space_reflections":screen_space_reflections_schema(),"path_tracing":path_tracing_schema(),"atmosphere":atmosphere_schema(),"fog":fog_schema(),"clouds":clouds_schema(),"weather":weather_schema(),"decals":decals_schema(),"render_features":{"type":"object","maxProperties":64,"propertyNames":{"pattern":"^[a-z0-9._-]{1,64}$"},"additionalProperties":{"type":"boolean"},"default":{},
                    "description":"Per-camera render feature overrides by stable feature name (for example engine.opaque, engine.shadows, engine.sprites, the UI features ui.sdf_text, ui.world and ui.color_filter of engine-ui-render, or a native feature such as world.terrain): false disables the feature in this camera view, true enables a feature that is off by default. Required features (engine.output) cannot be disabled. Unknown names are reported in the run report's render_pipeline.unknown_overrides."},"projection":{"oneOf":[
                    closed(json!({"kind":{"const":"perspective"},"fov_y_radians":{"type":"number","exclusiveMinimum":0,"exclusiveMaximum":std::f32::consts::PI},"near":{"type":"number","exclusiveMinimum":0},"far":{"type":"number","exclusiveMinimum":0}}), &["kind","fov_y_radians","near","far"]),
                    closed(json!({"kind":{"const":"orthographic"},"height":{"type":"number","exclusiveMinimum":0},"near":{"type":"number","exclusiveMinimum":0},"far":{"type":"number","exclusiveMinimum":0}}), &["kind","height","near","far"])
                ]}}),
                &[],
            ),
            example: json!({"projection":{"kind":"perspective","fov_y_radians":std::f32::consts::FRAC_PI_3,"near":0.1,"far":1000.0}}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.transform.is_none() {
            return Err(scene.component_error(entity, "Camera3D requires Transform"));
        }
        Ok(())
    }
}

fn weather_schema() -> Value {
    let preset = json!({"enum":["clear","cloudy","overcast","fog","ground_mist","rain",
        "thunderstorm","snow","hail","sandstorm"]});
    let time = json!({"type":"number","minimum":0,"maximum":86400});
    let level = json!({"type":"number","minimum":0,"maximum":1});
    let weather = closed(
        json!({
            "preset":preset,"from":{"anyOf":[preset,{"type":"null"}]},
            "start_seconds":time,"transition_seconds":time,
            "wind":{"type":"array","minItems":2,"maxItems":2,
                "items":{"type":"number","minimum":-100,"maximum":100}},
            "ground_height":{"type":"number","minimum":-1000000,"maximum":1000000},
            "quality":{"enum":["low","high"]},
            "particles":{"type":"integer","minimum":0,"maximum":8192},
            "seed":{"type":"integer","minimum":0,"maximum":u32::MAX},
            "sheltered":{"type":"boolean"},"lightning":level,"thunder":level,
            "strike_distance":{"type":"number","minimum":10,"maximum":2000}
        }),
        &[],
    );
    json!({"anyOf":[weather,{"type":"null"}]})
}

fn lighting_schema() -> Value {
    closed(
        json!({
            "ambient":{"type":"number","minimum":0,"maximum":1,"default":0.08,
                "description":"Ambient radiance added to lit materials (already exposed)."},
            "exposure":{"type":"number","minimum":1e-8,"maximum":1000,"default":1,
                "description":"Linear factor from photometric light units (lux, lumens) to output: a 1 lux directional light on a white diffuse surface gives exposure/pi. Physically based scenes use 1/(1.2*2^EV100), about 2.5e-5 for sunlight at EV100 15. Lights are DirectionalLight, PointLight, SpotLight and AreaLight entities."},
            "indirect":{"type":["string","null"],"minLength":1,
                "description":"Optional catalog indirect asset ID; externally prepared IBL and probe data. Absent uses constant ambient."}
        }),
        &[],
    )
}

fn upscaler_schema() -> Value {
    closed(
        json!({
            "mode":{"type":"string","enum":["none","dlss_sr","native_temporal","auto_temporal"],"default":"none",
                "description":"Temporal upscaler for the 3D scene; one owner supplies the jitter and one Upscale winner runs per view. dlss_sr requests NVIDIA DLSS Super Resolution (Vulkan, desktop `dlss` build feature, official NGX runtime, supported NVIDIA GPU); otherwise the scene renders natively and the run report states the fallback reason (it never becomes the native resolve). native_temporal requests the engine's own vendor-neutral WGSL temporal resolve (jitter, motion vectors, history, neighbourhood clipping, disocclusion rejection; not FSR, XeSS or DLSS). auto_temporal runs DLSS when it can and the native resolve otherwise. A running temporal resolve skips spatial_aa for that frame and the run report says so."},
            "quality":{"type":"string","enum":["ultra_performance","performance","balanced","quality","dlaa"],"default":"quality",
                "description":"Preset. dlaa renders at output resolution (anti-aliasing only); the others render smaller: NGX chooses the DLSS size, the native resolve uses per-axis scales 1/3, 0.5, 0.58 and 2/3 for ultra_performance, performance, balanced and quality."}
        }),
        &[],
    )
}

fn frame_generation_schema() -> Value {
    closed(
        json!({
            "mode":{"type":"string","enum":["off","dlss_fg"],"default":"off",
                "description":"dlss_fg requests NVIDIA DLSS Frame Generation (Vulkan, desktop `dlss` build feature, official SR and FG NGX runtimes, supported NVIDIA GPU, no native render passes); otherwise only real frames are presented and the run report states the fallback reason."},
            "multiplier":{"type":"integer","minimum":2,"maximum":4,"default":2,
                "description":"Presented frames per rendered frame (2 inserts one generated frame). Also limited at runtime by NGX's reported maximum."}
        }),
        &[],
    )
}

fn depth_of_field_schema() -> Value {
    json!({"oneOf":[closed(json!({
        "focus_distance":{"type":"number","exclusiveMinimum":0,"default":5.0,"description":"Positive view-space focus distance."},
        "focus_range":{"type":"number","exclusiveMinimum":0,"default":3.0,"description":"View-space distance from focus to maximum blur."},
        "max_radius_pixels":{"type":"number","minimum":0,"maximum":24,"default":8.0,"description":"Maximum output-pixel blur radius; zero skips the pass."},
        "edge_tolerance":{"type":"number","minimum":0,"default":0.5,"description":"Maximum view-space depth separation for a gather sample."}
    }), &[]), {"type":"null"}],"description":"Optional depth of field; absent or null disables it. Camera3D.render_features.effects.dof=false takes precedence."})
}

fn motion_blur_schema() -> Value {
    json!({"oneOf":[closed(json!({
        "shutter_scale":{"type":"number","minimum":0,"maximum":2,"default":0.5,"description":"Fraction of the current-to-previous motion path; zero skips the pass."},
        "max_radius_pixels":{"type":"number","minimum":0,"maximum":24,"default":16.0,"description":"Maximum output-pixel blur radius."},
        "edge_tolerance":{"type":"number","minimum":0,"default":0.5,"description":"Maximum view-space depth separation along the path."}
    }), &[]), {"type":"null"}],"description":"Optional motion blur; absent or null disables it. Camera3D.render_features.effects.motion_blur=false takes precedence."})
}

fn spatial_aa_schema() -> Value {
    json!({"oneOf":[closed(json!({
        "edge_threshold":{"type":"number","minimum":0,"maximum":1,"default":0.12,"description":"Relative local HDR-luma contrast threshold."},
        "strength":{"type":"number","minimum":0,"maximum":1,"default":0.75,"description":"Edge-directed blend fraction; zero skips the pass."}
    }), &[]), {"type":"null"}],"description":"Optional current-frame spatial AA; absent or null disables it. Camera3D.render_features.effects.spatial_aa=false takes precedence."})
}

fn path_tracing_schema() -> Value {
    let mut schema = closed(
        json!({
            "quality":{"type":"string","enum":["preview","balanced","native"],"default":"balanced","description":"Quarter, half or full viewport dimensions, rounded up."},
            "samples":{"type":"integer","minimum":1,"maximum":64,"default":8,"description":"Stationary samples per pixel."},
            "max_bounces":{"type":"integer","minimum":0,"maximum":8,"default":3,"description":"Secondary rays per path."}
        }),
        &[],
    );
    schema["description"] = json!(
        "Present requests progressive path tracing on this camera; absent or null selects raster rendering (docs/rendering-scene-paths.md)."
    );
    json!({"oneOf":[schema, {"type":"null"}]})
}

fn screen_space_reflections_schema() -> Value {
    json!({"oneOf":[closed(json!({
        "max_steps":{"type":"integer","minimum":1,"maximum":256,"default":64,"description":"Samples along each projected ray; the stride grows when the ray covers more pixels."},
        "max_distance":{"type":"number","exclusiveMinimum":0,"maximum":10000,"default":30.0,"description":"Longest ray in view-space units; hits fade over its last quarter."},
        "thickness":{"type":"number","exclusiveMinimum":0,"maximum":100,"default":0.5,"description":"View-space depth a ray may lie behind a surface and still hit it."},
        "roughness_cutoff":{"type":"number","exclusiveMinimum":0,"maximum":1,"default":0.4,"description":"Perceptual roughness above which a built-in lit surface is not reflected; the blend fades between half the cutoff and the cutoff."},
        "edge_fade":{"type":"number","minimum":0,"maximum":0.5,"default":0.1,"description":"Screen-edge fade width of the hit position as a screen fraction."},
        "intensity":{"type":"number","minimum":0,"maximum":4,"default":1.0,"description":"Multiplier of the traced radiance; zero skips the pass."}
    }), &[]), {"type":"null"}],"description":"Optional screen-space reflections of built-in lit materials over the opaque scene; absent or null disables them. Camera3D.render_features.engine.ssr=false takes precedence, and an enabled engine.rt.reflections replaces them for the camera. Custom-shader and unlit materials are not reflective."})
}

fn atmosphere_schema() -> Value {
    let coefficient = |default: f64, description: &str| json!({"type":"number","minimum":0,"maximum":0.01,"default":default,"description":description});
    let channels = |defaults: [f64; 3], maximum: f64, description: &str| json!({"type":"array","items":{"type":"number","minimum":0,"maximum":maximum},"minItems":3,"maxItems":3,"default":defaults,"description":description});
    let height = |default: f64, description: &str| json!({"type":"number","minimum":1,"maximum":1.0e6,"default":default,"description":description});
    json!({"oneOf":[closed(json!({
        "planet_radius":{"type":"number","minimum":1.0e3,"maximum":1.0e8,"default":6_360_000.0,"description":"Planet radius in metres. The surface is world y = 0."},
        "atmosphere_radius":{"type":"number","exclusiveMinimum":0,"default":6_460_000.0,"description":"Radius of the top of the atmosphere in metres; 100 m to 1e7 m above planet_radius."},
        "rayleigh_scattering":channels([5.802e-6, 13.558e-6, 33.1e-6], 0.01, "Rayleigh scattering at the ground per colour channel, 1/m."),
        "rayleigh_scale_height":height(8000.0, "Exponential scale height of Rayleigh density in metres."),
        "mie_scattering":coefficient(3.996e-6, "Mie scattering at the ground, 1/m."),
        "mie_absorption":coefficient(0.444e-6, "Mie absorption at the ground, 1/m."),
        "mie_scale_height":height(1200.0, "Exponential scale height of Mie density in metres."),
        "mie_anisotropy":{"type":"number","minimum":-0.99,"maximum":0.99,"default":0.8,"description":"Cornette-Shanks asymmetry; positive scatters forward."},
        "ozone_absorption":channels([0.650e-6, 1.881e-6, 0.085e-6], 0.01, "Ozone absorption at the centre of its layer per colour channel, 1/m."),
        "ozone_center_height":{"type":"number","minimum":0,"maximum":1.0e7,"default":25_000.0,"description":"Altitude of the ozone layer centre in metres."},
        "ozone_width":{"type":"number","minimum":1,"maximum":1.0e7,"default":15_000.0,"description":"Distance in metres from the layer centre to where ozone density reaches zero."},
        "ground_albedo":channels([0.3, 0.3, 0.3], 1.0, "Lambertian albedo of the planet seen below the horizon; the light it reflects into the air also brightens the sky."),
        "sun_angular_diameter":{"type":"number","minimum":0,"maximum":0.5,"default":0.0093,"description":"Sun disk angular diameter in radians; zero hides the disk."},
        "intensity":{"type":"number","minimum":0,"maximum":1000,"default":1.0,"description":"Multiplier on the sun irradiance (lux times lighting exposure) seen by the atmosphere; zero skips every pass."},
        "aerial_perspective_scale":{"type":"number","minimum":0,"maximum":1000,"default":1.0,"description":"Multiplier on geometry view distance for aerial perspective on opaque and blended meshes; one is physical, zero disables it."}
    }), &[]), {"type":"null"}],"description":"Optional atmosphere with multiple scattering (sky, planet, sun disks, aerial perspective, sky light on surfaces); absent or null disables it. The suns are the first four directional lights, whose lux is then the sun above the atmosphere: the air also dims and reddens it on surfaces, fog and clouds, down to zero after sunset. With no directional light the atmosphere draws nothing. Camera3D.render_features.engine.atmosphere=false and engine.atmosphere.aerial=false disable the passes individually."})
}

fn fog_schema() -> Value {
    let non_negative = |maximum: f64, default: f64, description: &str| json!({"type":"number","minimum":0,"maximum":maximum,"default":default,"description":description});
    let vec3 = |minimum: f64, maximum: f64, defaults: [f64; 3], description: &str| json!({"type":"array","items":{"type":"number","minimum":minimum,"maximum":maximum},"minItems":3,"maxItems":3,"default":defaults,"description":description});
    json!({"oneOf":[closed(json!({
        "density":non_negative(10.0, 0.01, "Extinction coefficient at base_height in 1/m; zero disables the fog."),
        "height_falloff":non_negative(1.0, 0.1, "Exponential decay of the density with height in 1/m; zero is uniform fog."),
        "base_height":{"type":"number","minimum":-1.0e7,"maximum":1.0e7,"default":0.0,"description":"World height in metres at which the density equals density; the floating origin is included."},
        "albedo":vec3(0.0, 1.0, [0.8, 0.85, 0.9], "Scattering albedo (fog colour under white light) per channel."),
        "anisotropy":{"type":"number","minimum":-0.99,"maximum":0.99,"default":0.3,"description":"Cornette-Shanks asymmetry of the in-scatter of the lights; positive scatters forward."},
        "sun_intensity":non_negative(1000.0, 1.0, "Multiplier on the in-scatter of the directional lights."),
        "ambient_intensity":non_negative(1000.0, 1.0, "Multiplier on the in-scatter of the view's ambient radiance (Camera3D.lighting.ambient)."),
        "sky_distance":non_negative(1.0e6, 10_000.0, "Distance in metres integrated along the view ray for sky (far-plane) pixels; zero leaves the sky unfogged."),
        "noise_amount":non_negative(1.0, 0.0, "Strength of the 3D noise modulation of the density, 1 +- amount; zero is pure height fog."),
        "noise_scale":{"type":"number","minimum":0.5,"maximum":1.0e5,"default":20.0,"description":"Noise cell size in metres."},
        "noise_distance":{"type":"number","minimum":1,"maximum":1.0e5,"default":300.0,"description":"Distance in metres from the camera marched with noise; beyond it the density is the unmodulated height fog."},
        "noise_steps":{"type":"integer","minimum":1,"maximum":64,"default":16,"description":"Noise segments per pixel."},
        "noise_seed":{"type":"integer","minimum":0,"maximum":4294967295u64,"default":0,"description":"Selects one of the noise patterns."},
        "wind":vec3(-200.0, 200.0, [0.0, 0.0, 0.0], "Wind velocity in m/s that advects the noise with the scene clock; zero keeps the fog static.")
    }), &[]), {"type":"null"}],"description":"Optional height fog (participating medium with exponential height density, optional wind-advected 3D noise, in-scatter of the scene's lights and the ambient) on opaque and transparent meshes, the water surface, the sky and screen-space reflections; absent or null disables it. Camera3D.render_features.engine.fog=false takes precedence. FogVolume components add local fog. While the camera is under water only the air seen through the water surface is fogged (docs/rendering-fog.md)."})
}

fn clouds_schema() -> Value {
    let non_negative = |maximum: f64, default: f64, description: &str| json!({"type":"number","minimum":0,"maximum":maximum,"default":default,"description":description});
    let vec3 = |minimum: f64, maximum: f64, defaults: [f64; 3], description: &str| json!({"type":"array","items":{"type":"number","minimum":minimum,"maximum":maximum},"minItems":3,"maxItems":3,"default":defaults,"description":description});
    json!({"oneOf":[closed(json!({
        "base_altitude":{"type":"number","minimum":-1.0e7,"maximum":1.0e7,"default":1500.0,"description":"World altitude in metres of the bottom of the cloud layer; the floating origin is included."},
        "top_altitude":{"type":"number","minimum":-1.0e7,"maximum":1.0e7,"default":3500.0,"description":"World altitude in metres of the top of the layer; must exceed base_altitude by 1 to 100000 metres."},
        "density":non_negative(1.0, 0.004, "Extinction coefficient in 1/m at full density; zero disables the clouds."),
        "coverage":non_negative(1.0, 0.5, "Fraction of the layer that holds cloud; zero disables the clouds, one fills it with the noise unchanged."),
        "albedo":vec3(0.0, 1.0, [1.0, 1.0, 1.0], "Scattering albedo per channel."),
        "anisotropy":{"type":"number","minimum":-0.99,"maximum":0.99,"default":0.6,"description":"Forward Cornette-Shanks asymmetry of the sun in-scatter (a fixed backward lobe is added)."},
        "sun_intensity":non_negative(1000.0, 1.0, "Multiplier on the in-scatter of the first directional light."),
        "ambient_intensity":non_negative(1000.0, 1.0, "Multiplier on the in-scatter of the view's ambient radiance (Camera3D.lighting.ambient)."),
        "multiple_scattering":{"type":"boolean","default":true,"description":"Adds the three-octave multiple-scattering approximation to the sun term."},
        "noise_amount":non_negative(1.0, 1.0, "Strength of the fractal noise, mix(1, noise, amount); zero is a uniform layer."),
        "noise_scale":{"type":"number","minimum":1.0,"maximum":1.0e6,"default":1500.0,"description":"Size of the base noise cell in metres."},
        "noise_octaves":{"type":"integer","minimum":1,"maximum":4,"default":3,"description":"Number of noise octaves."},
        "noise_seed":{"type":"integer","minimum":0,"maximum":4294967295u64,"default":0,"description":"Selects one of the noise patterns."},
        "wind":vec3(-200.0, 200.0, [0.0, 0.0, 0.0], "Wind velocity in m/s that advects the noise with the scene clock; zero keeps the clouds static."),
        "max_distance":{"type":"number","minimum":1.0,"maximum":1.0e6,"default":40000.0,"description":"Farthest distance in metres the view ray is marched."},
        "fade_distance":non_negative(1.0e7, 0.0, "Horizon fade: cloud opacity is scaled by exp(-entry distance / fade_distance); zero turns the fade off."),
        "primary_steps":{"type":"integer","minimum":1,"maximum":96,"default":48,"description":"Midpoint samples along the view ray per pixel."},
        "light_steps":{"type":"integer","minimum":1,"maximum":12,"default":6,"description":"Midpoint samples toward the sun per view sample."},
        "light_distance":{"type":"number","minimum":1.0,"maximum":1.0e5,"default":800.0,"description":"Length in metres of the light march toward the sun."},
        "planet_radius":{"type":"number","minimum":0,"maximum":1.0e8,"default":0.0,"description":"Radius in metres of the planet the layer curves around, with its surface at world y = 0: zero for a flat layer, else at least 1000. A camera with an atmosphere uses that planet instead."},
        "shadow_strength":non_negative(1.0, 0.0, "Share of the direct light of the first directional light that an opaque cloud removes from surfaces and fog; zero turns the cloud shadows off."),
        "shadow_distance":{"type":"number","minimum":100.0,"maximum":1.0e5,"default":10_000.0,"description":"Distance in metres around the camera that the cloud shadows cover; a smaller one is sharper."},
        "curl":non_negative(1.0, 0.0, "How far a swirl shifts the noise: at one by a fifth of a noise cell on average, rarely by more than one and at most by two to three; zero turns it off."),
        "erosion":non_negative(1.0, 0.0, "How deep fine noise eats into the thin edges of the clouds; zero turns it off."),
        "weather":cloud_weather_schema(),
        "downscale":{"type":"integer","enum":[1, 2, 4],"default":1,"description":"Edge in pixels of the block that shares one marched ray per frame: 1 marches every pixel, 2 a quarter and 4 a sixteenth of them."},
        "temporal":{"type":"boolean","default":true,"description":"With a downscale above 1, fills the pixels that are not marched from the frames before; false only interpolates."}
    }), &[]), {"type":"null"}],"description":"Optional volumetric cloud layer (ray-marched, self-shadowed, wind-advected) over opaque geometry and sky and in front of blended meshes and water; absent or null disables it. The sun is the first directional light. With an atmosphere the layer curves around its planet and its air reddens the sunlight on the clouds. Camera3D.render_features.engine.clouds=false takes precedence (docs/rendering-clouds.md)."})
}

fn cloud_weather_schema() -> Value {
    let share = |default: f64, description: &str| json!({"type":"number","minimum":0,"maximum":1,"default":default,"description":description});
    json!({"oneOf":[closed(json!({
        "cells":{"type":"integer","enum":[2, 4, 8, 16, 32, 64],"default":16,"description":"Size of a weather system in base noise cells: noise_scale * cells metres."},
        "coverage_variation":share(0.6, "Share by which the coverage falls in fair and rises in overcast places."),
        "density_variation":share(0.0, "Share by which the density falls in fair and rises in overcast places."),
        "height_variation":share(0.4, "Share of the layer's thickness that the cloud tops lose in the fairest places."),
        "seed":{"type":"integer","minimum":0,"maximum":4294967295u64,"default":0,"description":"Selects one of the weather patterns."},
        "offset":{"type":"array","items":{"type":"number","minimum":-1.0e7,"maximum":1.0e7},"minItems":2,"maxItems":2,"default":[0.0, 0.0],"description":"Moves the pattern along world x and z in metres."}
    }), &[]), {"type":"null"}],"default":null,"description":"Optional regions of fairer and more overcast sky, drifting with the wind; absent or null is the same weather everywhere."})
}

fn decals_schema() -> Value {
    json!({"type":"array","maxItems":64,"default":[],"items":closed(json!({
        "position":{"type":"array","items":{"type":"number","minimum":-100000,"maximum":100000},"minItems":3,"maxItems":3,"default":[0,0,0],"description":"World position of the box centre."},
        "rotation":{"type":"array","items":{"type":"number"},"minItems":4,"maxItems":4,"default":[0,0,0,1],"description":"Orientation quaternion [x, y, z, w]; finite and nonzero. The decal faces local +Z and projects toward -Z."},
        "half_extents":{"type":"array","items":{"type":"number","exclusiveMinimum":0,"maximum":100000},"minItems":3,"maxItems":3,"default":[0.5,0.5,0.5],"description":"Half size of the projection box along local X, Y and Z."},
        "albedo":{"type":"array","items":{"type":"number","minimum":0,"maximum":1},"minItems":3,"maxItems":3,"default":[1,1,1],"description":"Linear albedo."},
        "opacity":{"type":"number","minimum":0,"maximum":1,"default":1.0,"description":"Opacity of the albedo response."},
        "blend":{"enum":["multiply","paint"],"default":"multiply","description":"multiply: lit * lerp(1, albedo, opacity). paint: lerp(lit, albedo * luma(lit), opacity)."},
        "emissive":{"type":"array","items":{"type":"number","minimum":0,"maximum":1000},"minItems":3,"maxItems":3,"default":[0,0,0],"description":"Radiance added where the decal covers the surface; not scaled by opacity."},
        "normal_opacity":{"type":"number","minimum":0,"maximum":1,"default":0.0,"description":"How far the decal flattens the normal map of the surface to its geometric normal; not scaled by opacity."},
        "roughness":{"type":"number","minimum":0,"maximum":1,"default":0.5,"description":"Perceptual roughness of the decal, applied by roughness_opacity."},
        "roughness_opacity":{"type":"number","minimum":0,"maximum":1,"default":0.0,"description":"How far roughness replaces the roughness of the surface; not scaled by opacity."},
        "max_angle":{"type":"number","exclusiveMinimum":0,"maximum":std::f64::consts::FRAC_PI_2,"default":1.2217,"description":"Largest radians between the surface normal and the decal axis that still receives the decal."},
        "angle_fade":{"type":"number","minimum":0,"default":0.2618,"description":"Fade width in radians below max_angle; at most max_angle."},
        "edge_fade":{"type":"number","minimum":0,"maximum":1,"default":0.1,"description":"Fade width at each box face as a fraction of the half extent."}
    }), &[]),"description":"Optional projected decals in world space, drawn in list order. Absent or empty disables them. Camera3D.render_features.engine.decals=false takes precedence. Decals tint the lit scene colour of opaque surfaces and can flatten the normal map and change the roughness of built-in lit materials before they are lit (docs/rendering-decals.md)."})
}
