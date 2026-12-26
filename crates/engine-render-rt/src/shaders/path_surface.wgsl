// One storage binding. upload.rs writes light count, 12 words per light,
// 20 words per material, then packed texels and pairs of UV floats.
@group(1) @binding(2) var<storage, read> paths: array<u32>;

fn path_light_count() -> u32 {
    return paths[0] & 0x7fffffffu;
}

fn path_rgb(i: u32) -> vec3f {
    return bitcast<vec3f>(vec3u(paths[i], paths[i+1u], paths[i+2u]));
}

fn path_record(instance: u32) -> u32 {
    let index = min(rt_instances[instance].material, pt_params.b.w - 1u);
    return 1u + path_light_count() * 12u + index * 20u;
}

fn path_uv(offset: u32, vertex: u32) -> vec2f {
    let i = offset + vertex * 2u;
    return bitcast<vec2f>(vec2u(paths[i], paths[i+1u]));
}

fn path_texel(m: u32, instance: u32, primitive: u32, b: vec2f) -> vec4f {
    let size = vec2u(paths[m+13u], paths[m+14u]);
    if size.x == 0u { return vec4f(1.0); }
    let mesh = rt_geometries[rt_instances[instance].geometry];
    let v = rt_triangle_vertices(mesh, primitive) - vec3u(mesh.vertex_offset);
    if any(v >= vec3u(paths[m+16u])) { return vec4f(1.0); }
    let offset = paths[m+15u];
    let uv = path_uv(offset,v.x) * (1.0-b.x-b.y) +
             path_uv(offset,v.y) * b.x + path_uv(offset,v.z) * b.y;
    let xy = min(vec2u(fract(uv)*vec2f(size)), size - vec2u(1u));
    let rgba = unpack4x8unorm(paths[paths[m+12u] + xy.y*size.x + xy.x]);
    let rgb = select(pow((rgba.rgb + 0.055)/1.055, vec3f(2.4)), rgba.rgb/12.92,
                     rgba.rgb <= vec3f(0.04045));
    return vec4f(rgb, rgba.a);
}

// All BLASes contain only triangles. Confirming candidates avoids ray restarts
// and handles arbitrarily close masked layers on primary, secondary and shadow rays.
fn path_hit(origin: vec3f, dir: vec3f, distance: f32, flags: u32) -> RtHit {
    if (paths[0] & 0x80000000u) == 0u {
        if flags == 0u { return rt_closest_hit(origin,dir,0.0,distance,pt_params.b.z); }
        var shadow: RtHit;
        shadow.hit = rt_occluded(origin,dir,0.0,distance,pt_params.b.z);
        return shadow;
    }
    var rq: ray_query;
    rayQueryInitialize(&rq, rt_tlas, RayDesc(RAY_FLAG_FORCE_NO_OPAQUE | flags,
                       pt_params.b.z, 0.0, distance, origin, dir));
    loop {
        if !rayQueryProceed(&rq) { break; }
        let c = rayQueryGetCandidateIntersection(&rq);
        let m = path_record(c.instance_index);
        let cutoff = bitcast<f32>(paths[m+11u]);
        if cutoff == 0.0 || bitcast<f32>(paths[m+3u]) *
            path_texel(m,c.instance_index,c.primitive_index,c.barycentrics).a >= cutoff {
            rayQueryConfirmIntersection(&rq);
        }
    }
    let x = rayQueryGetCommittedIntersection(&rq);
    var hit: RtHit;
    if x.kind == RAY_QUERY_INTERSECTION_TRIANGLE {
        hit.hit = true;
        hit.t = x.t;
        hit.barycentrics = x.barycentrics;
        hit.instance_index = x.instance_index;
        hit.primitive_index = x.primitive_index;
        hit.world_to_object = x.world_to_object;
    }
    return hit;
}

struct PathSurface {
    position: vec3f,
    geometric: vec3f,
    normal: vec3f,
    base: vec3f,
    emission: vec3f,
    metal: f32,
    rough: f32,
    glass: f32,
    eta: f32,
}

fn path_surface(hit: RtHit, origin: vec3f, dir: vec3f) -> PathSurface {
    let s = rt_surface(hit, origin, dir);
    let m = path_record(hit.instance_index);
    let base = path_rgb(m) * path_texel(m,hit.instance_index,hit.primitive_index,hit.barycentrics).rgb;
    let entering = dot(s.geometric_normal,dir) < 0.0;
    let g = select(-s.geometric_normal, s.geometric_normal, entering);
    var n = s.shading_normal;
    if dot(n,g) < 0.0 { n = -n; }
    if !rt_all_finite(n) || dot(n,dir) >= 0.0 || dot(n,g) <= 0.0 { n = g; }
    let ior = bitcast<f32>(paths[m+7u]);
    let factors = path_rgb(m+8u);
    return PathSurface(s.position,g,n,base,path_rgb(m+4u),factors.x,factors.y,factors.z,
                       select(ior,1.0/ior,entering));
}
