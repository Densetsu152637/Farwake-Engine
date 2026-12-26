fn cloud_field(q:vec2f) -> f32 {
    let warp = fbm(q*.68);
    return fbm(q+warp*.91)*.85+.15*warp;
}
// Orthographic slice through the wind-sheared bank. Backlit optical
// thickness controls transmission and a wider lobe approximates multiple scatter.
fn light_transport(p:vec2f, solar:vec2f, t:f32, thickness:f32) -> vec3f {
    let toward = solar-p;
    let r = length(toward);
    let ray = normalize(vec3f(toward*2.4,.45));
    let point = vec3f(p*vec2f(9.,15.)-vec2f(.035*t,0.),.52);
    let extinction = max(0.,thickness+.025)*16.;
    var tau = 0.;
    var scattered = vec3f(0.);
    for (var i=0;i<9;i++) {
        let d = (f32(i)+.5)/9.;
        let q = point+vec3f(0.,0.,d*1.8);
        let water = extinction*(.32+.97*cloud_volume(q));
        let absorb = 1.-exp(-water*.24);
        var shade = 0.;
        for(var k=1;k<=5;k++){
            let step = f32(k)*.23;
            shade += cloud_volume(q+ray*step)*.53;
        }
        let optical = (1.-d)*extinction*(.56+shade);
        let direct = exp(-optical);
        // Approximate lateral diffusion within the cloud. Neighbouring light
        // paths can feed the shadowed side, with a warmer, wider red lobe.
        let across = normalize(vec3f(ray.z,0.,-ray.x));
        let spread = across*(.12+.28*d);
        let sides = cloud_volume(q+spread+ray*.5)+cloud_volume(q-spread+ray*.5);
        let side_depth = (1.-d)*extinction*(.56+1.325*sides);
        let diffuse = exp(-side_depth*vec3f(.13,.21,.32));
        let multiple = .40*exp(-optical*.31)+.20*diffuse;
        scattered += exp(-tau)*absorb*(direct*vec3f(1.,.62,.30)+multiple*vec3f(1.,.38,.21));
        tau += water*.24;
    }
    let phase = .23+.77*pow(1.+r*r*18.,-1.5);
    return scattered*phase;
}
// Trace from the eye through illuminated haze. The projected cloud plane
// occludes the sun at a different point along each view ray.
fn heavens(p:vec2f,t:f32,sun:f32) -> vec3f {
    let x = p.x;
    let y = p.y;
    let r = length(p-vec2f(0,sun));
    let dusk = smoothstep(.3,6.7,t);
    let center = exp(-abs(x)*2.85);
    var sky = background_sky(p,t,sun);
    // Sloping, wind-sheared cumulus banks, rim-lit from below.
    for(var i=0;i<3;i++){
        let j = f32(i);
        let q = vec2f(x*.79-t*.0025,y*1.9+abs(x)*.03)* (4.8+j*3.7)+vec2f(32.7+j*11.4,7.+j*14.1);
        let height = .026+.21*pow(abs(x),1.5);
        let band = smoothstep(.004,.027,y)*(1.-smoothstep(height*.52,height+.04+j*.018,y));
        let side = smoothstep(.12,.54,abs(x));
        let field = cloud_field(q);
        let density = field-.605+.246*band-.16*exp(-abs(x)*13.)+.049*side-.13*(1.-side)*(1.-band);
        let a = smoothstep(-.024,.038,density)*smoothstep(.001,.019,y);
        let edge = exp(-max(0.,density)*26.);
        let lit = clamp((field-cloud_field(q+vec2f(-sign(x)*.056,-.068)))*5.5,0.,1.);
        let tint = mix(vec3f(.39,.24,.36),vec3f(.98,.52,.26),center);
        let shadow = vec3f(.052,.07,.145)+vec3f(.15,.12,.19)*(1.-field)*(.9-.25*j);
        let clouds = shadow + tint*(.33*edge+.58*lit)*exp(-y*5.3)*(.52+.48*dusk);
        let rim = vec3f(.62,.22,.075)*exp(-r*5.)*(edge*.86+lit*.75+.11);
        var cloud_light = clouds+rim;
        if a > .001 {
            let volume = light_transport(p,vec2f(0.,sun),t,density);
            cloud_light += volume*(.34+.52*dusk)*exp(-2.7*y)/(1.+.55*j);
        }
        sky = mix(sky,cloud_light,a*.96);
    }
    return solar_halo(sky,p,t,sun);
}
fn scenery(p:vec2f,t:f32) -> vec3f {
    let sun = elevation(t);
    let depth = max(-p.y,0.);
    let w = vec2f(p.x*18.,log(.013+depth)*112.+t*.39);
    let n = noise(w)+.47*noise(w*2.3)-.735;
    let ripple = n*(.002+depth*.045)*smoothstep(0.,.026,depth);
    let reflected = vec2f(p.x+ripple*.24,abs(p.y)+ripple);
    var c = sample_sky(reflected,t,sun);
    if p.y < 0. {
        let grazing = clamp(depth/sqrt(1.+dot(p,p)),0.,1.);
        let fresnel = .0204+.9796*pow(1.-grazing,5.);
        c *= vec3f(.83,.88,.96)*(.45+.50*fresnel);
        c += vec3f(.035,.06,.085)*depth;
        let glitter = smoothstep(.2,.57,n)*exp(-abs(p.x)*16./(.31+depth*3.))*exp(-depth*5.);
        c += vec3f(.48,.25,.092)*glitter*smoothstep(1.,4.,t);
    }
    c += vec3f(.11,.067,.04)*exp(-abs(p.y)*1350.);
    return c;
}
