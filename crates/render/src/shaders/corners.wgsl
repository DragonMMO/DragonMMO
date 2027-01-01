//use shared
// Dark corners: how much of the sky things nearby hide, and the light that they send instead. Done at half the size of the
// picture.
// After Jimenez and others, "Practical Realtime Strategies for Accurate Indirect Occlusion" (2016).

@group(1) @binding(0) var depth_map: texture_2d<f32>;
@group(1) @binding(1) var shape_map: texture_2d<f32>;
// The light that they send, on average over all sides, and how much of the sky is left.
@group(1) @binding(2) var to: texture_storage_2d<rgba16float, write>;
// Everything solid in the last frame, as it was lit.
@group(1) @binding(3) var last_light: texture_2d<f32>;

// 1 if there is no last frame.
var<immediate> fresh: u32;

const SLICES: i32 = 2;
const STEPS: i32 = 4;
// Metres that are looked at.
const REACH: f32 = 2.6;

fn flat_away(uv: vec2f, level: f32) -> vec3f {
    let depth = textureSampleLevel(depth_map, sharp_clamp, uv, level).r;
    return away(uv, max(depth, 1e-7));
}

/// How much of the sky counts between straight to the eye and `high`, in a slice that is bent by the angle with `s` and `c`.
fn part(high: f32, bend: f32, s: f32, c: f32) -> f32 { return 0.25 * (-cos(2.0 * high - bend) + c + 2.0 * high * s); }

/// What a place near the surface looked like in the last frame.
fn sent_from(p: vec3f) -> vec3f {
    // After the camera jumped, that picture shows another place.
    if fresh == 1u { return vec3f(0.0); }
    let q = g.before * vec4f(p, 1.0);
    let uv = vec2f(q.x, -q.y) / q.w * 0.5 + 0.5;
    if q.w <= 0.0 || any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { return vec3f(0.0); }
    // Single glittering pixels would flicker on everything around them.
    return min(textureSampleLevel(last_light, smooth_clamp, uv, 0.0).rgb, vec3f(0.35 * brightness(g.light) + 0.02));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(to));
    if any(vec2f(id.xy) >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / size;
    let depth = textureLoad(depth_map, id.xy, 0).r;
    let deep = g.near / max(depth, 1e-7);
    if depth == 0.0 || deep > 900.0 {
        textureStore(to, id.xy, vec4f(0.0, 0.0, 0.0, 1.0));
        return;
    }
    let p = away(uv, depth);
    let v = normalize(-p);
    let shape = unpack_direction(textureLoad(shape_map, vec2u(uv * g.size), 0).xy * 2.0 - 1.0);
    // Leaves are also seen from behind. The side that counts is the one towards the eye.
    let n = shape - v * 2.0 * min(dot(shape, v), 0.0);
    // Farther things are looked at with a wider reach, so distant woods have depth, too.
    let reach = REACH * (1.0 + deep * 0.02);
    let pixels = min(reach * g.focal / deep / g.size.y, 0.22);
    if pixels * size.y < 1.5 {
        textureStore(to, id.xy, vec4f(0.0, 0.0, 0.0, 1.0));
        return;
    }
    let noise = grain(vec2f(id.xy));
    let more = grain(vec2f(id.yx) + 31.0);
    var open = 0.0;
    var sent = vec3f(0.0);
    for (var i = 0; i < SLICES; i++) {
        let turn = (f32(i) + noise) * PI / f32(SLICES);
        let step = vec2f(cos(turn), sin(turn));
        // The plane through the eye that holds the line in the picture.
        let side = normalize(away(uv + step * 0.01, depth) - p);
        let along = normalize(side - v * dot(side, v));
        let axis = cross(along, v);
        let flat = n - axis * dot(n, axis);
        let long = length(flat);
        let bend = sign(dot(along, flat)) * acos(clamp(dot(flat, v) / max(long, 1e-4), -1.0, 1.0));
        let s = sin(bend);
        let c = cos(bend);
        // The sky that is still open on both sides.
        var horizon = vec2f(-1.0);
        var left = vec2f(part(bend + PI * 0.5, bend, s, c), part(bend - PI * 0.5, bend, s, c));
        for (var j = 0; j < STEPS; j++) {
            let t = square((f32(j) + more) / f32(STEPS)) + 0.02;
            let o = step * t * pixels * vec2f(g.size.y / g.size.x, 1.0);
            let level = clamp(log2(t * pixels * size.y) - 3.0, 0.0, 4.0);
            let a = flat_away(uv + o, level) - p;
            let b = flat_away(uv - o, level) - p;
            let la = length(a);
            let lb = length(b);
            let ca = mix(dot(a / la, v), -1.0, saturate(la / reach - 0.35));
            let cb = mix(dot(b / lb, v), -1.0, saturate(lb / reach - 0.35));
            // What something hides of the sky is what it lights.
            if ca > horizon.x {
                horizon.x = ca;
                let now = part(min(acos(ca), bend + PI * 0.5), bend, s, c);
                if left.x - now > 0.004 { sent += sent_from(p + a) * (left.x - now) * long; }
                left.x = min(left.x, now);
            }
            if cb > horizon.y {
                horizon.y = cb;
                let now = part(max(-acos(cb), bend - PI * 0.5), bend, s, c);
                if left.y - now > 0.004 { sent += sent_from(p + b) * (left.y - now) * long; }
                left.y = min(left.y, now);
            }
        }
        open += long * (left.x + left.y);
    }
    textureStore(to, id.xy, vec4f(max(sent, vec3f(0.0)) / f32(SLICES), saturate(open / f32(SLICES))));
}
