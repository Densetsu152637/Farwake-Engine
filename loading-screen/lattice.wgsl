// Value noise read from the hash lattice baked once. The repeating bilinear
// sampler performs the interpolation, so the field repeats every LATTICE cells.
@group(0) @binding(1) var lattice: texture_2d<f32>;
@group(0) @binding(2) var wrap: sampler;
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = p-i;
    let u = f*f*(3.-2.*f);
    return textureSampleLevel(lattice,wrap,(i+u+.5)/LATTICE,0.).x;
}
