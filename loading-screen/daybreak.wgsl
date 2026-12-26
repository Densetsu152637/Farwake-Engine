fn curtain(p:vec2f,t:f32,phase:f32)->vec3f {
    var sum = vec3f(0.);
    for(var i=0;i<24;i++){
        let z = f32(i)/24.;
        let u = p.x*(1.+z*.6) + phase + .18*p.y + t*.008;
        let bow = .31 + .109*sin(u*4.9+z*1.9)+.035*sin(13.*u+t*.21+z*2.)+
            .029*noise(vec2f(u*13.,z*3.))+z*.10;
        let y = p.y-bow;
        let rib = noise(vec2f(u*95.+z*12.,t*.24+phase));
        let beams = (.24+.76*rib)*(.2+.8*noise(vec2f(u*24.,t*.17)));
        let shape = smoothstep(-.008,.012,y)*exp(-max(y,0.)*(11.+7.*rib));
        let hue = mix(vec3f(.095,.76,.62),vec3f(.42,.18,.66),smoothstep(.01,.125,y));
        sum += hue*beams*shape;
    }
    return sum*.092;
}
fn density3(q:vec3f) -> f32 {
    let cell = floor(q.z);
    let f = fract(q.z);
    let b = q.xy+cell*vec2f(17.1,32.8);
    return mix(noise(b),noise(b+vec2f(17.1,32.8)),f*f*(3.-2.*f));
}
fn cloud_volume(q:vec3f) -> f32 {
    let field = .54*density3(q)+.27*density3(q*2.13+13.7)+.13*density3(q*4.41+32.)+.06*density3(q*9.2);
    return smoothstep(.448,.71,field);
}
fn shafts(p:vec2f,s:vec2f,t:f32)->f32 {
    let d = p-s;
    var light = 0.;
    for(var i=0;i<40;i++){
        let z = (f32(i)+.5)/40.;
        let x = s+d*(.21+.78*z);
        let q = (x-vec2f(t*.0016,0.))*vec2f(31.,18.)+vec2f(18.1,7.53);
        let water = .61*noise(q)+.26*noise(2.19*q)+.13*noise(q*5.23);
        let visibility = exp(-max(0.,water-.39)*19.);
        light += visibility*exp(-z*1.36);
    }
    let cone = smoothstep(.004,.092,d.y)*(1.-smoothstep(.07,.37,d.y));
    return light/40.*cone*exp(-length(d)*3.9);
}
fn elevation(t:f32) -> f32 {
    let remaining = 1.-clamp(t/6.95,0.,1.);
    return mix(-.038,.060,1.-remaining*remaining);
}
fn background_sky(p:vec2f,t:f32,sun:f32) -> vec3f {
    let x = p.x;
    let y = p.y;
    let r = length(p-vec2f(0,sun));
    let dusk = smoothstep(.3,6.7,t);
    let center = exp(-abs(x)*2.85);
    var sky = mix(vec3f(.16,.21,.36),vec3f(.017,.031,.093),smoothstep(.0,.46,y));
    sky += vec3f(.06,.04,.11)*(fbm(p*4.+8.)-.4);
    sky += stars(p,t)*smoothstep(.08,.36,y);
    sky += curtain(p,t,0.) + curtain(p*vec2f(-1.,1.05)+vec2f(.22,-.09),t,1.5)*.56;
    let glow = mix(vec3f(.51,.19,.19),vec3f(.85,.38,.17),dusk);
    sky += glow*(.09+.86*center)*exp(-y*13.);
    sky += vec3f(.15,.055,.10)*exp(-y*5.8);
    sky += vec3f(.23,.12,.061)*exp(-r*12.)*dusk;
    let disk = 1.-smoothstep(.0346,.0353,r);
    sky = mix(sky,vec3f(.994,.70,.405)+vec3f(0.,.16,.20)*smoothstep(.0,.09,y),disk);
    return sky;
}
fn solar_halo(base:vec3f,p:vec2f,t:f32,sun:f32)->vec3f {
    let y = p.y;
    let r = length(p-vec2f(0,sun));
    let dusk = smoothstep(.3,6.7,t);
    let center = exp(-abs(p.x)*2.85);
    let glow = mix(vec3f(.51,.19,.19),vec3f(.85,.38,.17),dusk);
    var sky = base;
    sky += shafts(p,vec2f(0.,sun),t)*vec3f(1.,.60,.37)*(.46+1.85*dusk);
    sky += glow*.36*exp(-y*60.)*center;
    sky += vec3f(.21,.13,.057)*exp(-r*13.)*dusk;
    sky += vec3f(.12,.075,.04)*exp(-abs(r-.035)*60.)*dusk;
    return sky;
}
