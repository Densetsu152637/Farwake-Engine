// One texel per lattice cell. Cells are centred on the origin, where the
// wrapped samples match the analytic noise.
@fragment fn fs_bake(@builtin(position) frag:vec4f)->@location(0) vec4f {
    let c = floor(frag.xy);
    return vec4f(hash(select(c,c-LATTICE,c>=vec2f(LATTICE*.5))));
}
