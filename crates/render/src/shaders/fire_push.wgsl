//use fire
// Lets the pressure push the gas.

@group(1) @binding(3) var velocity: texture_3d<f32>;
@group(1) @binding(4) var split: texture_3d<f32>;
@group(1) @binding(5) var pressure: texture_3d<f32>;
@group(1) @binding(6) var to: texture_storage_3d<rgba16float, write>;

fn side(id: vec3i, step: vec3i, open: bool, own: f32) -> f32 {
    if !open { return own; }
    let q = id + step;
    if any(q < vec3i(0)) || any(q >= vec3i(fire.cells)) { return 0.0; }
    return textureLoad(pressure, q, 0).x;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let i = vec3i(id);
    let open = u32(textureLoad(split, i, 0).y);
    let own = textureLoad(pressure, i, 0).x;
    let slope = vec3f(
        side(i, vec3i(1, 0, 0), (open & 1u) != 0u, own) - side(i, vec3i(-1, 0, 0), (open & 2u) != 0u, own),
        side(i, vec3i(0, 1, 0), (open & 4u) != 0u, own) - side(i, vec3i(0, -1, 0), (open & 8u) != 0u, own),
        side(i, vec3i(0, 0, 1), (open & 16u) != 0u, own) - side(i, vec3i(0, 0, -1), (open & 32u) != 0u, own));
    let v = textureLoad(velocity, i, 0).xyz - slope * 0.5 / fire.cell;
    textureStore(to, id, vec4f(clamp(v, vec3f(-140.0), vec3f(140.0)), own));
}
