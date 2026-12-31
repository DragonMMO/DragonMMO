// Rings on calm water around what touches it. See `rings.rs`.

// How many there are, and then for each of them: where it is, how wide its waves are and how strong they are;
// seconds since it began, seconds since nothing touches the water there any more, and how fast it grows.
@group(1) @binding(12) var<storage, read> rings: array<vec4f, 33>;

/// How they tilt the surface at a place, and how high that is, from -1 to 1. A pixel is so many metres wide there.
fn ringed(p: vec2f, foot: f32) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0; i < i32(rings[0].x); i++) {
        let at = rings[1 + i * 2];
        let age = rings[2 + i * 2];
        let away = p - at.xy;
        let far = length(away);
        let wide = at.z;
        let front = age.x * age.z;
        if far > front || far > 14.0 * wide { continue; }
        let back = age.y * age.z;
        // Waves in the middle of a train. Its first and its last ones are low.
        let train = smoothstep(front, front - 1.6 * wide, far) * smoothstep(back - 1.5 * wide, back + wide, far + 0.01);
        // No two rings are alike.
        let turn = 2.0 * PI * (far - front) / wide;
        let uneven = 0.70 + 0.30 * sin(turn * 0.37 + at.x);
        // They get lower on their way, and what is too small to see is none.
        let left = exp(-far / (4.6 * wide)) * smoothstep(0.10 * wide, 0.5 * wide, far) * smoothstep(0.50, 0.18, foot / wide);
        sum += vec3f(away / max(far, 0.001) * sin(turn), cos(turn)) * (at.w * train * uneven * left);
    }
    return sum;
}
