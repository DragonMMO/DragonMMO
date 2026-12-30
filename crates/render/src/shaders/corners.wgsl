//use shared
// Dark corners: how much of the sky things nearby hide. Done at half the size of the picture.
// After Jimenez and others, "Practical Realtime Strategies for Accurate Indirect Occlusion" (2016).

@group(1) @binding(0) var depth_map: texture_2d<f32>;
@group(1) @binding(1) var shape_map: texture_2d<f32>;
@group(1) @binding(2) var to: texture_storage_2d<rg16float, write>;

const SLICES: i32 = 2;
const STEPS: i32 = 4;
// Metres that are looked at.
const REACH: f32 = 2.6;

fn flat_away(uv: vec2f, level: f32) -> vec3f {
    let depth = textureSampleLevel(depth_map, sharp_clamp, uv, level).r;
    return away(uv, max(depth, 1e-7));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(to));
    if any(vec2f(id.xy) >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / size;
    let depth = textureLoad(depth_map, id.xy, 0).r;
    let deep = g.near / max(depth, 1e-7);
    if depth == 0.0 || deep > 900.0 {
        textureStore(to, id.xy, vec4f(1.0, min(deep, 60000.0), 0.0, 0.0));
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
        textureStore(to, id.xy, vec4f(1.0, deep, 0.0, 0.0));
        return;
    }
    let noise = grain(vec2f(id.xy));
    let more = grain(vec2f(id.yx) + 31.0);
    var open = 0.0;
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
        var horizon = vec2f(-1.0);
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
            horizon = max(horizon, vec2f(ca, cb));
        }
        let low = max(-acos(horizon.y), bend - PI * 0.5);
        let high = min(acos(horizon.x), bend + PI * 0.5);
        let s = sin(bend);
        let c = cos(bend);
        open += long * 0.25 * ((-cos(2.0 * low - bend) + c + 2.0 * low * s) + (-cos(2.0 * high - bend) + c + 2.0 * high * s));
    }
    textureStore(to, id.xy, vec4f(saturate(open / f32(SLICES)), deep, 0.0, 0.0));
}
