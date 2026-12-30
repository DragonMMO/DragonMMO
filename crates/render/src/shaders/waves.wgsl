//use shared
// The shape of the sea, after Jerry Tessendorf, "Simulating Ocean Water" (2001): a spectrum of waves
// that turns into a surface. Three squares of different size overlap, and each repeats.

@group(1) @binding(0) var<storage, read> spectrum: array<vec4f>;
@group(1) @binding(1) var<storage, read_write> data: array<mat4x2f>;
@group(1) @binding(2) var shift: texture_storage_2d_array<rgba16float, write>;
@group(1) @binding(3) var slope: texture_storage_2d_array<rgba16float, write>;

const N: u32 = 128u;
const METRES = array<f32, 3>(211.0, 37.0, 6.7);

var<workgroup> line: array<mat4x2f, 128>;

fn times(a: vec2f, b: vec2f) -> vec2f { return vec2f(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x); }

/// The waves of this moment, each value holding two real ones.
fn waves(cascade: u32, x: u32, z: u32) -> mat4x2f {
    let k = (vec2f(f32(x), f32(z)) - f32(N / 2u)) * 2.0 * PI / METRES[cascade];
    let long = length(k);
    if long < 1e-5 { return mat4x2f(); }
    let s = spectrum[(cascade * N + z) * N + x];
    let turn = sqrt(9.81 * long) * g.time;
    let e = vec2f(cos(turn), sin(turn));
    let h = times(s.xy, e) + times(s.zw, vec2f(e.x, -e.y));
    // Multiplied by i.
    let i = vec2f(-h.y, h.x);
    let u = k / long;
    let dx = -i * u.x;
    let dz = -i * u.y;
    let turned = mat4x2f(dx, h * k.x * u.y, i * k.y, h * k.y * u.y);
    return mat4x2f(h, dz, i * k.x, h * k.x * u.x)
        + mat4x2f(
            vec2f(-turned[0].y, turned[0].x),
            vec2f(-turned[1].y, turned[1].x),
            vec2f(-turned[2].y, turned[2].x),
            vec2f(-turned[3].y, turned[3].x),
        );
}

fn step(id: u32, half: u32) {
    let k = id % half;
    let a = id / half * half * 2u + k;
    let b = a + half;
    let turn = PI * f32(k) / f32(half);
    let e = vec2f(cos(turn), sin(turn));
    let x = line[a];
    let y = line[b];
    let t = mat4x2f(times(y[0], e), times(y[1], e), times(y[2], e), times(y[3], e));
    line[a] = x + t;
    line[b] = x - t;
}

fn mirrored(i: u32) -> u32 { return reverseBits(i) >> 25u; }

@compute @workgroup_size(64)
fn rows(@builtin(local_invocation_index) id: u32, @builtin(workgroup_id) at: vec3u) {
    for (var i = id; i < N; i += 64u) { line[mirrored(i)] = waves(at.y, i, at.x); }
    workgroupBarrier();
    for (var half = 1u; half < N; half *= 2u) {
        step(id, half);
        workgroupBarrier();
    }
    for (var i = id; i < N; i += 64u) { data[(at.y * N + at.x) * N + i] = line[i]; }
}

@compute @workgroup_size(64)
fn columns(@builtin(local_invocation_index) id: u32, @builtin(workgroup_id) at: vec3u) {
    for (var i = id; i < N; i += 64u) { line[mirrored(i)] = data[(at.y * N + i) * N + at.x]; }
    workgroupBarrier();
    for (var half = 1u; half < N; half *= 2u) {
        step(id, half);
        workgroupBarrier();
    }
    for (var i = id; i < N; i += 64u) {
        // The spectrum has its middle in the middle, so every second value is upside down.
        let v = line[i] * select(1.0, -1.0, ((i + at.x) & 1u) == 1u);
        // Less than 0 pulls water towards the crests, which makes them sharp.
        let push = -1.05;
        let folded = (1.0 + push * v[3].x) * (1.0 + push * v[3].y) - push * push * v[1].y * v[1].y;
        let p = vec2u(at.x, i);
        textureStore(shift, p, at.y, vec4f(v[0].y * push, v[0].x, v[1].x * push, folded));
        let s = v[2] / max(vec2f(1.0) + push * v[3], vec2f(0.35));
        textureStore(slope, p, at.y, vec4f(s, dot(s, s), folded));
    }
}
