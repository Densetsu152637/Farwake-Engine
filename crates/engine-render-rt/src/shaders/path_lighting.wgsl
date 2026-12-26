fn path_fresnel(f0: vec3f, cosine: f32) -> vec3f {
    return mix(f0, vec3f(1.0), pow(clamp(1.0-cosine,0.0,1.0),5.0));
}

fn path_smith(cosine: f32, a2: f32) -> f32 {
    let c = max(cosine,0.00001);
    return 2.0*c / (c + sqrt(a2 + (1.0-a2)*c*c));
}

// Lambert and separable Smith GGX. Bound the direct lobe for delta lights.
fn path_brdf(s: PathSurface, v: vec3f, l: vec3f) -> vec3f {
    let diffuse = s.base / RT_PI;
    if s.metal == 0.0 { return diffuse; }
    let h = normalize(l+v);
    let alpha = max(0.01,s.rough*s.rough);
    let a2 = alpha*alpha;
    let nh = clamp(dot(s.normal,h),0.0,1.0);
    let d = 1.0 + (a2-1.0)*nh*nh;
    let distribution = a2 / (RT_PI*d*d);
    let nl = max(0.00001,dot(s.normal,l));
    let nv = max(0.00001,dot(s.normal,v));
    let visibility = path_smith(nl,a2)*path_smith(nv,a2) / (4.0*nl*nv);
    let metal = path_fresnel(s.base,dot(v,h))*distribution*visibility;
    return mix(diffuse,metal,s.metal);
}

// Estimate the sum with one uniform light sample and at most one shadow ray.
fn path_direct(s: PathSurface, v: vec3f, bias: f32) -> vec3f {
    let count = path_light_count();
    if count == 0u || s.glass == 1.0 { return vec3f(0.0); }
    let i = 1u + 12u * min(u32(rt_rand()*f32(count)),count-1u);
    let reach = bitcast<f32>(paths[i+3u]);
    let axis = path_rgb(i+4u);
    var energy = path_rgb(i+8u) * f32(count);
    var l = -axis;
    var distance = pt_params.c.x;
    let origin = s.position + s.geometric*bias;
    if reach > 0.0 {
        let delta = path_rgb(i) - origin;
        let r = length(delta);
        if !(r > 0.00001 && r < reach && r <= distance) { return vec3f(0.0); }
        l = delta / r;
        distance = r;
        let falloff = 1.0 - pow(r/reach,4.0);
        energy *= falloff*falloff / max(r*r,0.0001);
        let outer = bitcast<f32>(paths[i+11u]);
        if outer >= -1.0 {
            energy *= smoothstep(outer,bitcast<f32>(paths[i+7u]),dot(axis,-l));
        }
    }
    let cosine = dot(s.normal,l);
    if cosine <= 0.0 || dot(s.geometric,l) <= 0.0 || all(energy == vec3f(0.0)) {
        return vec3f(0.0);
    }
    if path_hit(origin,l,distance,RAY_FLAG_TERMINATE_ON_FIRST_HIT).hit { return vec3f(0.0); }
    return (1.0-s.glass) * energy * cosine * path_brdf(s,v,l);
}
