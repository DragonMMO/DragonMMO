//use fire
//use shadows
//use air
// Looks through the fire at half the size of the picture. The other pixels come from the frames before.

@group(1) @binding(3) var velocity: texture_3d<f32>;
@group(1) @binding(4) var state: texture_3d<f32>;
@group(1) @binding(5) var coarse: texture_3d<f32>;
@group(1) @binding(6) var filled: texture_3d<f32>;
@group(1) @binding(7) var noise: texture_3d<f32>;
@group(1) @binding(8) var depth_map: texture_depth_2d;
@group(1) @binding(9) var shade_map: texture_2d<f32>;
@group(1) @binding(10) var cloud_shade: texture_2d<f32>;
@group(1) @binding(11) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(12) var air: texture_3d<f32>;
@group(1) @binding(13) var<storage, read> ambient: array<vec4f, 9>;
// Light, and how much of what is behind it is covered.
@group(1) @binding(14) var to: texture_storage_2d<rgba16float, write>;
// How it moved on the screen and how far away it is in metres, both times how much it covers, and that.
@group(1) @binding(15) var to_motion: texture_storage_2d<rgba16float, write>;

const STEPS: i32 = 190;

/// Curls that are smaller than the cells ride on the gas. Two sets take turns, so that none is pulled apart.
fn curls(p: vec3f, v: vec3f) -> vec4f {
    let turn = fire.time * 2.6;
    let a = fract(turn);
    let b = fract(turn + 0.5);
    let q = p + vec3f(floor(turn) * 0.37, 0.0, 0.0);
    let r = p + vec3f(floor(turn + 0.5) * 0.53 + 3.1, 1.7, 0.0);
    let one = textureSampleLevel(noise, smooth_repeat, (q - v * a / 2.6) / 5.2, 0.0);
    let two = textureSampleLevel(noise, smooth_repeat, (r - v * b / 2.6) / 5.2, 0.0);
    return mix(one, two, abs(2.0 * a - 1.0));
}

// Metres from the mouth in which the jet is too thin for the cells, so that it has a shape of its own.
const THIN: f32 = 12.0;
/// How far inside the mouth it begins.
const THROAT: f32 = 0.75;

/// How wide the jet is so far from the mouth.
fn width(s: f32) -> f32 { return 0.21 + 0.09 * max(s, 0.0) + 0.12 * min(s, 0.0); }

/// The jet right after the mouth at a place that is so far along and so far off its middle: heat and soot.
fn stream(q: vec3f, s: f32, off: f32) -> vec2f {
    let wide = width(s);
    // Streaks fly out with it.
    let side = q - fire.ahead * s;
    let n = textureSampleLevel(noise, smooth_repeat, vec3f((s - fire.time * 46.0) / 10.0, side.y / 1.7, side.z / 1.7), 0.0);
    let m = textureSampleLevel(noise, smooth_repeat, vec3f((s - fire.time * 46.0) / 3.5, side.y / 0.8, side.z / 0.8), 0.0);
    let rough = smoothstep(-0.2, 2.0, s);
    let edge = off / wide + ((n.x - 0.5) * 1.7 + (m.x - 0.5) * 1.3) * rough;
    let much = smoothstep(1.05, 0.45, edge) * (1.0 - smoothstep(0.35 * THIN, THIN, s))
        * smoothstep(fire.stream.x - 0.1, fire.stream.x + 0.6, s + THROAT)
        // Its front is round and torn.
        * smoothstep(fire.stream.y, fire.stream.y - 3.0, s + 2.2 * square(off / wide) + 4.0 * n.y - 1.0);
    // White in the middle, and orange around it.
    return vec2f(1.24 - 0.46 * saturate(edge) - (0.24 * (1.0 - n.w) + 0.30 * (1.0 - m.w)) * rough, much * min(2.2 / wide, 10.0));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(to);
    if any(id.xy >= size) { return; }
    let pixel = min(id.xy * 2u + drawn_corner(), vec2u(g.size) - 1u);
    let uv = (vec2f(pixel) + 0.5) / g.size;
    let depth = textureLoad(depth_map, pixel, 0);
    let seen = away(uv, max(depth, 1e-7));
    let way = normalize(seen);
    let o = fire.eye;
    let d = (vec4f(way, 0.0) * fire.turn).xyz;
    let block = fire.cells * fire.cell;
    let a = -o / d;
    let b = (block - o) / d;
    let low = min(a, b);
    let high = max(a, b);
    let begin = max(max(low.x, max(low.y, low.z)), 0.15);
    let end = min(min(high.x, min(high.y, high.z)), select(length(seen) / fire.scale, 1e6, depth == 0.0));
    if end <= begin {
        textureStore(to, id.xy, vec4f(0.0));
        textureStore(to_motion, id.xy, vec4f(0.0));
        return;
    }
    let world_eye = g.eye / fire.scale;
    let fine = fire.cell * 0.7;
    var t = begin + fine * grain(vec2f(id.xy));
    // Smoke is dark, but it takes some light from the sky and the sun.
    let there = g.eye + way * (begin + end) * 0.5 * fire.scale;
    let sky = ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.26;
    let sun = g.light * mountain_shadow(there) * cloud_shadow(there) * 0.030;
    let to_light = (vec4f(g.to_light, 0.0) * fire.turn).xyz;
    var light = vec3f(0.0);
    var left = 1.0;
    var mean = 0.0;
    var pace = vec3f(0.0);
    for (var i = 0; i < STEPS && t < end && left > 0.015; i++) {
        let place = o + d * t;
        let q = place - fire.mouth;
        let s = dot(q, fire.ahead);
        let off = length(q - fire.ahead * s);
        // Metres to the jet, if it is near.
        let beside = max(max(off - width(s) * 1.4, -THROAT - s), s - THIN);
        if textureSampleLevel(coarse, smooth_clamp, place / block, 0.0).a < 0.012 && beside > 0.0 {
            t += clamp(beside * 0.9, 0.06, fire.cell * 3.0);
            continue;
        }
        // Close to the mouth the jet is thin, and so are its curls.
        let gone_by = distance(place, fire.mouth);
        var step = fine * (0.4 + 0.6 * smoothstep(2.0, 14.0, gone_by) + t * 0.006);
        if beside < step { step = min(step, max(width(s) * 0.4, 0.05)); }
        // Between two steps of the fire, everything has moved on a little.
        var v = textureSampleLevel(velocity, smooth_clamp, place / block, 0.0).xyz;
        let p = place - v * fire.late;
        let turned = (fire.turn * vec4f(v, 0.0)).xyz;
        let n = curls(world_eye + way * t, turned);
        let strong = 0.25 + 0.75 * smoothstep(2.0, 16.0, gone_by);
        var c = textureSampleLevel(state, smooth_clamp, (p + (n.xyz - 0.5) * 3.4 * strong) / block, 0.0);
        c.z = max(c.z - (1.0 - n.w) * 0.55 * strong * saturate(1.6 - c.z), 0.0) * 1.35;
        c.x *= 0.66 + 0.68 * n.w;
        // The block is round, and ends softly and raggedly on all sides.
        let side = length(place.yz / block.yz * 2.0 - 1.0);
        let ends = min(place.x, block.x - place.x) - n.w * 1.2 + 0.6;
        c.z *= smoothstep(0.0, 3.0, ends) * smoothstep(1.08, 0.72, side + (n.w - 0.5) * 0.9);
        // Cold smoke is thin. Around the dragon and in flight there is hardly any, or it would hide the fire.
        let smoky = smoothstep(10.0, 42.0, place.x - fire.mouth.x) * fire.still;
        let glows = smoothstep(mix(0.40, 0.10, smoky), mix(0.64, 0.45, smoky), c.x);
        c.z *= mix(0.25 * smoky, 1.0, glows);
        var moves = turned;
        if beside <= 0.0 {
            let thin = stream(q, s, off);
            if thin.y > 0.001 {
                c.x = mix(c.x, thin.x, thin.y / (thin.y + c.z));
                moves = mix(turned, (fire.turn * vec4f(fire.ahead * 46.0, 0.0)).xyz, thin.y / (thin.y + c.z));
                c.z += thin.y;
            }
        }
        let gone = 1.0 - exp(-c.z * THICK * step);
        if gone > 0.0005 {
            // Smoke stands in its own shadow.
            let before = textureSampleLevel(coarse, smooth_clamp, (place + to_light * 1.6) / block, 0.0).a
                + textureSampleLevel(coarse, smooth_clamp, (place + to_light * 4.0) / block, 0.0).a;
            let day = sky * (0.55 + 0.45 * exp(-before)) + sun * exp(-1.6 * before);
            let lit = textureSampleLevel(filled, smooth_clamp, place / block, 0.0).rgb;
            light += left * gone * (hot(c.x) + lit * 0.05 + day);
            mean += left * gone * t;
            pace += left * gone * moves;
            left *= 1.0 - gone;
        }
        t += step;
    }
    let covers = 1.0 - left;
    textureStore(to, id.xy, vec4f(light, covers));
    if covers < 0.002 {
        textureStore(to_motion, id.xy, vec4f(0.0));
        return;
    }
    let far = mean / covers * fire.scale;
    // Seconds and metres of the fire, turned into those of the world.
    let moving = pace / covers * fire.passed * fire.scale;
    let now = way * far;
    let motion = moved(g.steady * vec4f(now, 1.0), g.before * vec4f(now - moving, 1.0));
    textureStore(to_motion, id.xy, vec4f(vec3f(motion, far) * covers, covers));
}
