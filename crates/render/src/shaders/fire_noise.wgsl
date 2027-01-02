//use shared
// Four noises for flames and smoke, as a block that repeats without seams. All of them are folded into themselves as gas is
// when it swirls. Each smaller version of the block leaves out what is too fine for it.
//
// x and z are smooth. y is round hills with sharp creases between them, and never less than about 0.5. w is the same
// nearly everywhere, and darker along thin threads.

@group(1) @binding(0) var to: texture_storage_3d<rgba8unorm, write>;

/// Four noises from about -0.5 to 0.5 with so many cells along each side.
fn slopes(p: vec3f, count: i32, seed: u32) -> vec4f {
    let q = p * f32(count);
    let i = vec3i(floor(q));
    let f = q - floor(q);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var sum = vec4f(0.0);
    for (var k = 0; k < 8; k++) {
        let o = vec3i(k & 1, (k >> 1u) & 1, k >> 2u);
        let w = mix(1.0 - u, u, vec3f(o));
        let c = vec3u(((i + o) % count + count) % count) + seed;
        let d = f - vec3f(o);
        let all = vec4f(
            dot(normalize(random3(c) - 0.4999), d),
            dot(normalize(random3(c + 211u) - 0.4999), d),
            dot(normalize(random3(c + 503u) - 0.4999), d),
            dot(normalize(random3(c + 821u) - 0.4999), d),
        );
        sum += all * (w.x * w.y * w.z);
    }
    return sum;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let side = textureDimensions(to).x;
    var p = (vec3f(id) + 0.5) / f32(side);
    p += slopes(p, 4, 1031u).xyz * 0.16;
    p += slopes(p, 8, 2053u).xyz * 0.07;
    var smooth_ones = vec2f(0.0);
    var hills = 0.0;
    var threads = 0.0;
    var much = 1.0;
    var thin = 1.0;
    for (var i = 0u; (8u << i) <= side; i++) {
        let n = slopes(p, 4 << i, i * 97u);
        smooth_ones += n.xz * much;
        hills += abs(n.y) * much;
        // Threads are a fifth as wide as the cells, so the last size has no room for them.
        if (16u << i) <= side { threads += square(max(1.0 - abs(n.w) * 5.0, 0.0)) * thin; }
        much *= 0.55;
        thin *= 0.60;
    }
    // All four spread as far around 0.5 as the flames expect.
    let all = vec4f(smooth_ones.x * 0.68, hills * 0.62 - 0.07, smooth_ones.y * 0.68, (0.56 - threads) * 0.42);
    textureStore(to, id, saturate(all + 0.5));
}
