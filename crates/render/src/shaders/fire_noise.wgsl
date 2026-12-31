//use shared
// Four smooth noises for flames, as a block that repeats without seams.

@group(1) @binding(0) var to: texture_storage_3d<rgba8unorm, write>;

fn value(p: vec3f, count: i32, seed: u32) -> vec4f {
    let q = p * f32(count);
    let i = vec3i(floor(q));
    let f = q - floor(q);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var sum = vec4f(0.0);
    for (var k = 0; k < 8; k++) {
        let o = vec3i(k & 1, (k >> 1u) & 1, k >> 2u);
        let w = mix(1.0 - u, u, vec3f(o));
        let c = vec3u(((i + o) % count + count) % count);
        sum += vec4f(random3(c + seed), random3(c + seed + 511u).x) * w.x * w.y * w.z;
    }
    return sum;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let p = (vec3f(id) + 0.5) / vec3f(textureDimensions(to));
    var sum = vec4f(0.0);
    var much = 0.5;
    for (var i = 0u; i < 4u; i++) {
        sum += (value(p, 4 << i, i * 97u) - 0.5) * much;
        much *= 0.55;
    }
    textureStore(to, id, saturate(sum * 1.5 + 0.5));
}
