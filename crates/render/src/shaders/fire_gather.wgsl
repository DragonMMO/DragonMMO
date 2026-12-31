//use fire
// The light of 4 × 4 × 4 cells together, and whether there is anything in them.

@group(1) @binding(3) var state: texture_3d<f32>;
@group(1) @binding(4) var to: texture_storage_3d<rgba16float, write>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    var light = vec3f(0.0);
    var most = 0.0;
    for (var i = 0u; i < 8u; i++) {
        // Between eight cells, so that all 64 count.
        let corner = vec3f(vec3u(i & 1u, (i >> 1u) & 1u, i >> 2u)) * 2.0 + 1.0;
        let s = textureSampleLevel(state, smooth_clamp, (vec3f(id) * 4.0 + corner) / fire.cells, 0.0);
        light += hot(s.x) * (1.0 - exp(-s.z * THICK * 4.0 * fire.cell));
        most = max(most, max(s.z, s.x * 0.3));
    }
    textureStore(to, id, vec4f(light / 8.0, most));
}
