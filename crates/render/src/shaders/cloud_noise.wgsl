//use shared
// Lumps for clouds, as a block that repeats without seams: round ones in several sizes.

@group(1) @binding(0) var to: texture_storage_3d<rgba8unorm, write>;

fn wrapped(i: vec3i, n: i32) -> vec3u { return vec3u(((i % n) + n) % n); }

/// 1 in the middle of round cells, and 0 between them.
fn cells(p: vec3f, n: i32, seed: u32) -> f32 {
    let q = p * f32(n);
    let i = vec3i(floor(q));
    let f = q - floor(q);
    var least = 1.0;
    for (var k = 0; k < 27; k++) {
        let o = vec3i(k % 3, k / 3 % 3, k / 9) - 1;
        let d = vec3f(o) + random3(wrapped(i + o, n) + seed) - f;
        least = min(least, dot(d, d));
    }
    return 1.0 - sqrt(least);
}

fn slope(i: vec3i, n: i32, f: vec3f) -> f32 {
    let r = random3(wrapped(i, n) + 91u) * 2.0 - 1.0;
    return dot(normalize(r + 1e-4), f);
}

fn smooth_noise(p: vec3f, n: i32) -> f32 {
    let q = p * f32(n);
    let i = vec3i(floor(q));
    let f = q - floor(q);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var sum = 0.0;
    for (var k = 0; k < 8; k++) {
        let o = vec3i(k & 1, (k >> 1u) & 1, k >> 2u);
        let w = mix(1.0 - u, u, vec3f(o));
        sum += slope(i + o, n, f - vec3f(o)) * w.x * w.y * w.z;
    }
    return sum;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let p = (vec3f(id) + 0.5) / vec3f(textureDimensions(to));
    var swirl = 0.0;
    var size = 0.5;
    for (var n = 4; n <= 32; n *= 2) {
        swirl += smooth_noise(p, n) * size;
        size *= 0.5;
    }
    let round = cells(p, 4, 0u) * 0.625 + cells(p, 8, 5u) * 0.25 + cells(p, 16, 9u) * 0.125;
    let base = saturate((swirl * 0.9 + 0.5 + round * 0.75) / 1.45);
    let fine = cells(p, 10, 13u) * 0.6 + cells(p, 20, 17u) * 0.28 + cells(p, 40, 21u) * 0.12;
    textureStore(to, id, vec4f(base, fine, 0.0, 0.0));
}
