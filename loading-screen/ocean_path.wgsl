// Analytic path tracer for the ocean film. Distances in metres, Y up.
// All rays see the same wind-advected cloud volume between z=700 and 1200.
fn extinction(pos:vec3f,t:f32)->f32 {
    if pos.y < 2. || pos.y>370. || pos.z<700. || pos.z>1200. {return 0.;}
    let q = pos*vec3f(.006,.016,.007)-vec3f(.032*t,0.,0.);
    let height = 34.+220.*pow(min(1.,abs(pos.x)*.001),1.6);
    let mask = smoothstep(2.,18.,pos.y)*(1.-smoothstep(height*.43,height+41.,pos.y));
    let mass = cloud_volume(q+vec3f(31.2,9.,4.));
    return .039*mask*mass*smoothstep(35.,245.,abs(pos.x));
}
fn visibility(x:vec3f,sun:vec3f,t:f32)->f32 {
    let step = (1200.-x.z)/sun.z/8.;
    var tau = 0.;
    for(var i=0;i<8;i++){
        tau += extinction(x+sun*((f32(i)+.5)*step),t)*step;
    }
    return exp(-tau);
}
// Sample an isotropic phase function. Its PDF cancels the phase factor.
fn scatter_dir(u:vec2f)->vec3f {
    let z = 1.-2.*u.x;
    let phi = 6.2831853*u.y;
    let r = sqrt(max(0.,1.-z*z));
    return vec3f(cos(phi)*r,sin(phi)*r,z);
}
fn scenery(p:vec2f,t:f32)->vec3f {
    let sun = elevation(t);
    var eye = vec3f(0.,1.6,0.);
    var ray = normalize(vec3f(p,1.));
    var weight = vec3f(1.);
    var deep = vec3f(0.);
    if ray.y<0. {
        // Exact intersection with the mean water plane. Two travelling
        // capillary waves perturb the optical normal of the interface.
        eye += ray*(-eye.y/ray.y);
        let wave_strength = smoothstep(.003,.055,-ray.y);
        let n = normalize(vec3f(wave_strength*.002*sin(eye.x*3.+eye.z*1.7+t),
            1.,wave_strength*(.003*cos(eye.z*4.-t*1.8)+.002*sin(eye.x*2.+t))));
        let cos_i = clamp(dot(-ray,n),0.,1.);
        let fresnel = .0204+.9796*pow(1.-cos_i,5.);
        weight = vec3f(.88,.92,.99)*fresnel;
        deep = (1.-fresnel)*vec3f(.026,.061,.108);
        ray = reflect(ray,n);
        ray.y = abs(ray.y);
    }
    let q = ray.xy/ray.z;
    let environment = solar_halo(background_sky(q,t,sun),q,t,sun);
    let radiance = transport(eye,ray,t,environment*environment,normalize(vec3f(0.,sun,1.)));
    return sqrt(weight*radiance+deep*deep);
}
