//use fire
// Finds the pressure that keeps gas from piling up. Like on a chessboard, black and white cells take turns.

@group(1) @binding(3) var split: texture_3d<f32>;
@group(1) @binding(4) var pressure: texture_storage_3d<r32float, read_write>;

var<immediate> white: u32;

fn side(id: vec3i, step: vec3i, open: bool, own: f32) -> f32 {
    if !open { return own; }
    let q = id + step;
    if any(q < vec3i(0)) || any(q >= vec3i(fire.cells)) { return 0.0; }
    return textureLoad(pressure, q).x;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) half: vec3u) {
    let i = vec3i(vec3u(half.x * 2u + ((half.y + half.z + white) & 1u), half.y, half.z));
    let s = textureLoad(split, i, 0).xy;
    let open = u32(s.y);
    let own = textureLoad(pressure, i).x;
    let sum = side(i, vec3i(1, 0, 0), (open & 1u) != 0u, own) + side(i, vec3i(-1, 0, 0), (open & 2u) != 0u, own)
        + side(i, vec3i(0, 1, 0), (open & 4u) != 0u, own) + side(i, vec3i(0, -1, 0), (open & 8u) != 0u, own)
        + side(i, vec3i(0, 0, 1), (open & 16u) != 0u, own) + side(i, vec3i(0, 0, -1), (open & 32u) != 0u, own);
    textureStore(pressure, i, vec4f(mix(own, (sum - s.x) / 6.0, 1.6)));
}
