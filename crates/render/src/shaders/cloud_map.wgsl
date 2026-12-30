//use shared
// Where clouds are, seen from above. They drift with the wind.

@group(1) @binding(0) var to: texture_storage_2d<rgba8unorm, write>;

/// Noise that repeats after `n` cells.
fn wrapped_noise(p: vec2f, n: i32, seed: u32) -> f32 {
    let i = vec2i(floor(p));
    let f = p - floor(p);
    let u = f * f * (3.0 - 2.0 * f);
    var v = array<f32, 4>();
    for (var k = 0; k < 4; k++) {
        let q = i + vec2i(k & 1, k >> 1u);
        v[k] = random3(vec3u(vec2u(((q % n) + n) % n), seed)).x;
    }
    return mix(mix(v[0], v[1], u.x), mix(v[2], v[3], u.x), u.y);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(to));
    let p = (uv - 0.5) * 16000.0;
    // Fair-weather clouds in streets along the wind.
    let q = (p - g.drift) / 16000.0;
    var lumps = 0.0;
    var size = 0.5;
    for (var n = 9; n <= 36; n *= 2) {
        lumps += wrapped_noise(q * f32(n), n, u32(n)) * size;
        size *= 0.5;
    }
    let large = wrapped_noise(q * 5.0, 5, 3u);
    let cover = smoothstep(0.0, 0.42, lumps * 1.14 + large * 0.16 - 0.84 + g.cloud_cover * 0.75);
    // Most stay low, and a few grow into towers.
    let tower = wrapped_noise(q * 7.0, 7, 11u);
    let high = 0.22 + 0.36 * large * lumps + 0.50 * smoothstep(0.62, 0.95, tower) * smoothstep(0.5, 1.0, cover);
    textureStore(to, id.xy, vec4f(cover, high, wrapped_noise(q * 23.0, 23, 29u), 0.0));
}
