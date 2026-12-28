struct Scatter {
    dir: vec3f,
    weight: vec3f,
}

fn path_glass(s: PathSurface, dir: vec3f) -> Scatter {
    let n = s.geometric;
    let transmitted = refract(dir,n,s.eta);
    let f = (1.0-s.eta)/(1.0+s.eta);
    let reflectance = select(path_fresnel(vec3f(f*f),-dot(n,dir)).x,0.0,s.eta == 1.0);
    if dot(transmitted,transmitted) < 0.5 || rt_rand() < reflectance {
        return Scatter(reflect(dir,n),vec3f(1.0));
    }
    return Scatter(normalize(transmitted),s.base * (s.eta*s.eta));
}

fn path_scatter(s: PathSurface, dir: vec3f) -> Scatter {
    if rt_rand() < s.glass { return path_glass(s,dir); }
    var next: Scatter;
    if rt_rand() < s.metal {
        var h = s.normal;
        let alpha = max(0.001,s.rough*s.rough);
        if s.rough > 0.0 {
            let basis = rt_basis(s.normal);
            h = normalize(basis * rt_ggx_vndf(-dir * basis,alpha));
        }
        next.dir = reflect(dir,h);
        // VNDF sampling cancels D and the view masking term.
        next.weight = path_fresnel(s.base,-dot(dir,h)) *
                      path_smith(dot(next.dir,s.normal),alpha*alpha);
    } else {
        next = Scatter(rt_cosine_sample(s.normal),s.base);
    }
    if dot(next.dir,s.geometric) <= 0.0 || dot(next.dir,s.normal) <= 0.0 {
        next.weight = vec3f(0.0);
    }
    return next;
}

fn pt_radiance(origin_in: vec3f, dir_in: vec3f) -> vec3f {
    var origin = origin_in;
    var dir = dir_in;
    var radiance = vec3f(0.0);
    var throughput = vec3f(1.0);
    for (var depth = 0u; depth <= pt_params.a.w; depth++) {
        if !rt_all_finite(dir) || !rt_all_finite(origin) || dot(dir,dir) < 0.5 {
            atomicAdd(&pt_stats[0],1u);
            return vec3f(0.0);
        }
        let hit = path_hit(origin,dir,pt_params.c.x,0u);
        if !hit.hit {
            radiance += throughput * rt_sky(dir,pt_params.sky_zenith.xyz,pt_params.sky_horizon.xyz);
            break;
        }
        let s = path_surface(hit,origin,dir);
        let bias = rt_offset(s.position,pt_params.c.z);
        if !rt_all_finite(s.position) || !rt_all_finite(s.geometric) ||
           !rt_all_finite(s.position + s.geometric*bias) {
            atomicAdd(&pt_stats[0],1u);
            return vec3f(0.0);
        }
        radiance += throughput * (s.emission + path_direct(s,-dir,bias));
        if depth == pt_params.a.w { break; }
        let next = path_scatter(s,dir);
        throughput *= next.weight;
        if !rt_all_finite(throughput) { return throughput; }
        let peak = max(throughput.x,max(throughput.y,throughput.z));
        if peak == 0.0 { break; }
        if depth + 1u >= pt_params.b.x {
            let survival = clamp(peak,0.05,0.95);
            if rt_rand() >= survival { break; }
            throughput /= survival;
        }
        dir = next.dir;
        let sign_bias = select(-bias,bias,dot(dir,s.geometric) >= 0.0);
        origin = s.position + s.geometric*sign_bias;
    }
    return radiance;
}
