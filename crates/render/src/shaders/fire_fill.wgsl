//use fire
// Light of the lamps on the smoke.

@group(1) @binding(3) var<storage, read> lamps: array<vec4f, 34>;
@group(1) @binding(4) var to: texture_storage_3d<rgba16float, write>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let p = in_world((vec3f(id) + 0.5) * 4.0 * fire.cell);
    var sum = vec3f(0.0);
    for (var i = 1; i <= 16; i++) {
        let away = lamps[i * 2].xyz - p;
        sum += lamps[i * 2 + 1].rgb / (dot(away, away) + 9.0 * fire.scale * fire.scale);
    }
    textureStore(to, id, vec4f(sum / (4.0 * PI), 0.0));
}
