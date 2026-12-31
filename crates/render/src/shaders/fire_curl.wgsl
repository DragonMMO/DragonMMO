//use fire
// How fast the gas whirls in each cell, and around which axis.

@group(1) @binding(3) var velocity: texture_3d<f32>;
@group(1) @binding(4) var to: texture_storage_3d<rgba16float, write>;

fn at(id: vec3i, step: vec3i) -> vec3f {
    return textureLoad(velocity, clamp(id + step, vec3i(0), vec3i(fire.cells) - 1), 0).xyz;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let i = vec3i(id);
    let x = at(i, vec3i(1, 0, 0)) - at(i, vec3i(-1, 0, 0));
    let y = at(i, vec3i(0, 1, 0)) - at(i, vec3i(0, -1, 0));
    let z = at(i, vec3i(0, 0, 1)) - at(i, vec3i(0, 0, -1));
    let whirl = vec3f(y.z - z.y, z.x - x.z, x.y - y.x) * 0.5 / fire.cell;
    textureStore(to, id, vec4f(whirl, length(whirl)));
}
