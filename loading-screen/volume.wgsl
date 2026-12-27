// Cloud light on a grid, rebuilt each frame. Rays then march the volume with
// fixed steps and no random offset, so no grain remains to filter.
const LO = vec3f(-1300.,0.,690.);
const SPAN = vec3f(2600.,372.,520.);
const STEPS = 96;
// Extinction and sun visibility, then averaged indirect light.
@group(1) @binding(0) var direct_light: texture_3d<f32>;
@group(1) @binding(1) var indirect_light: texture_3d<f32>;
@group(1) @binding(2) var edge: sampler;
@group(1) @binding(3) var direct_out: texture_storage_3d<rgba16float, write>;
@group(1) @binding(4) var indirect_out: texture_storage_3d<rgba16float, write>;
fn cell_pos(id:vec3u,dim:vec3u)->vec3f { return LO+SPAN*(vec3f(id)+.5)/vec3f(dim); }
@compute @workgroup_size(4,4,4) fn direct_volume(@builtin(global_invocation_id) id:vec3u) {
    let dim = textureDimensions(direct_out);
    if any(id>=dim) {return;}
    let t = camera.view_projection[0][0];
    let x = cell_pos(id,dim);
    let sun = normalize(vec3f(0.,elevation(t),1.));
    let seen = select(1.,visibility(x,sun,t),x.z<1200.);
    textureStore(direct_out,id,vec4f(extinction(x,t),seen,0.,0.));
}
// Estimate in-scattering along 16 fixed directions with five steps of
// transmittance each. Store the sunlit share, the sky share and its upward part.
@compute @workgroup_size(4,4,4) fn indirect_volume(@builtin(global_invocation_id) id:vec3u) {
    let dim = textureDimensions(indirect_out);
    if any(id>=dim) {return;}
    let x = cell_pos(id,dim);
    var sum = vec3f(0.);
    for(var j=0;j<16;j++){
        let dir = scatter_dir(fract(vec2f(.75487767,.5698403)*(f32(j)+.5)));
        var through = 1.;
        for(var k=0;k<5;k++){
            let y = x+dir*((f32(k)+.5)*32.);
            let s = textureSampleLevel(direct_light,edge,(y-LO)/SPAN,0.).xy;
            let inside = all(y>LO) && all(y<LO+SPAN);
            let scatter = select(0.,1.-exp(-32.*s.x),inside);
            sum.x += through*scatter*s.y;
            through *= 1.-scatter;
        }
        sum.y += through;
        sum.z += through*max(0.,dir.y);
    }
    textureStore(indirect_out,id,vec4f(sum/16.,0.));
}
fn transport(eye:vec3f,ray:vec3f,t:f32,env:vec3f,sun:vec3f)->vec3f {
    let a = max(0.,(700.-eye.z)/ray.z);
    let b = (1200.-eye.z)/ray.z;
    if b<=a || (eye+a*ray).y>370. {return env;}
    let stride = (b-a)/f32(STEPS);
    let sunlight = vec3f(1.,.48,.23)*(.34+.95*smoothstep(-.034,.025,sun.y));
    let phase = .20+.80*pow(max(0.,dot(ray,sun)),15.);
    var light = vec3f(0.);
    var transmission = 1.;
    for(var i=0;i<STEPS;i++){
        let x = eye+ray*(a+(f32(i)+.5)*stride);
        let sigma = extinction(x,t);
        if sigma<=0. {continue;}
        let at = (x-LO)/SPAN;
        let absorbed = 1.-exp(-stride*sigma);
        let direct = sunlight*phase*textureSampleLevel(direct_light,edge,at,0.).y;
        let g = textureSampleLevel(indirect_light,edge,at,0.).xyz;
        let indirect = sunlight*g.x+vec3f(.018,.034,.079)*g.y+vec3f(.102,.126,.221)*g.z;
        light += transmission*absorbed*.94*(direct+indirect*.94);
        transmission *= 1.-absorbed;
        if transmission<.002 {break;}
    }
    return light+transmission*env;
}
