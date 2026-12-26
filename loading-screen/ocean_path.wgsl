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
// Stratified quadrature for the first event. Each event launches a
// secondary path. Estimate in-scattering along each sampled direction
// with five steps of transmittance and explicit sun visibility.
fn transport(eye:vec3f,ray:vec3f,t:f32,env:vec3f,sun:vec3f,seed:f32)->vec3f {
    let a = max(0.,(700.-eye.z)/ray.z);
    let b = (1200.-eye.z)/ray.z;
    if b<=a || (eye+a*ray).y>370. {return env;}
    let stride = (b-a)/24.;
    let sunlight = vec3f(1.,.48,.23)*(.34+.95*smoothstep(-.034,.025,sun.y));
    let phase = .20+.80*pow(max(0.,dot(ray,sun)),15.);
    var light = vec3f(0.);
    var transmission = 1.;
    for(var i=0;i<24;i++){
        let f = f32(i);
        let u = fract(seed*.15+f*.618034);
        let x = eye+ray*(a+(f+.2+.6*u)*stride);
        let sigma = extinction(x,t);
        if sigma<=0. {continue;}
        let absorbed = 1.-exp(-stride*sigma);
        let direct = sunlight*phase*visibility(x,sun,t);
        var indirect = vec3f(0.);
        for(var j=0;j<4;j++){
            let s = f*4.+f32(j);
            let dir = scatter_dir(fract(vec2f(.75487767,.5698403)*s+vec2f(seed*.3,seed*.2)));
            let step = 32.;
            var throughput = 1.;
            for(var k=0;k<5;k++){
                let y = x+dir*((f32(k)+.5)*step);
                let scatter = 1.-exp(-step*extinction(y,t));
                if scatter>0. {
                    indirect += sunlight*throughput*scatter*visibility(y,sun,t);
                }
                throughput *= 1.-scatter;
            }
            indirect += throughput*mix(vec3f(.018,.034,.079),vec3f(.12,.16,.30),max(0.,dir.y));
        }
        light += transmission*absorbed*.94*(direct+indirect*(.94/4.));
        transmission *= 1.-absorbed;
        if transmission<.002 {break;}
    }
    return light+transmission*env;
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
    let seed = fract(.06711056*floor(p.x*camera.view_projection[0].z)+.00583715*floor(p.y*camera.view_projection[0].z));
    let radiance = transport(eye,ray,t,environment*environment,normalize(vec3f(0.,sun,1.)),fract(52.982*seed));
    return sqrt(weight*radiance+deep*deep);
}
