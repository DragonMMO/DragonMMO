//use fire
// How much more gas leaves each cell than enters it, and which of its six sides are open.

@group(1) @binding(3) var velocity: texture_3d<f32>;
@group(1) @binding(4) var state: texture_3d<f32>;
@group(1) @binding(5) var solid: texture_3d<f32>;
@group(1) @binding(6) var to: texture_storage_3d<rg16float, write>;
@group(1) @binding(7) var pressure: texture_storage_3d<r32float, read_write>;

fn at(id: vec3i, step: vec3i) -> vec3f {
    return textureLoad(velocity, clamp(id + step, vec3i(0), vec3i(fire.cells) - 1), 0).xyz;
}

fn open(id: vec3i, step: vec3i, bit: u32) -> u32 {
    return select(0u, bit, textureLoad(solid, clamp(id + step, vec3i(0), vec3i(fire.cells) - 1), 0).r >= 0.0);
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let i = vec3i(id);
    let sides = open(i, vec3i(1, 0, 0), 1u) | open(i, vec3i(-1, 0, 0), 2u) | open(i, vec3i(0, 1, 0), 4u)
        | open(i, vec3i(0, -1, 0), 8u) | open(i, vec3i(0, 0, 1), 16u) | open(i, vec3i(0, 0, -1), 32u);
    let more = at(i, vec3i(1, 0, 0)).x - at(i, vec3i(-1, 0, 0)).x + at(i, vec3i(0, 1, 0)).y - at(i, vec3i(0, -1, 0)).y
        + at(i, vec3i(0, 0, 1)).z - at(i, vec3i(0, 0, -1)).z;
    // Gas that burns needs more room.
    let out = more * 0.5 / fire.cell - textureLoad(state, i, 0).w * 1.5;
    textureStore(to, id, vec4f(out * fire.cell * fire.cell, f32(sides), 0.0, 0.0));
    // The pressure of the last step is a good first guess.
    textureStore(pressure, id, vec4f(textureLoad(velocity, i, 0).w * 0.8));
}
