//use shared
// Puts many frames together into one that is sharp and calm, at the size of the screen. This is both
// anti-aliasing and upscaling.

@group(1) @binding(0) var current: texture_2d<f32>;
@group(1) @binding(1) var motion_map: texture_2d<f32>;
@group(1) @binding(2) var depth_map: texture_depth_2d;
// The last number is how many frames are in it.
@group(1) @binding(3) var history: texture_2d<f32>;
@group(1) @binding(4) var to: texture_storage_2d<rgba16float, write>;
// How fire moves and its distance, both times how much it covers, and that. One empty pixel without a fire.
@group(1) @binding(5) var fire_map: texture_2d<f32>;

struct Told {
    // 1 if there is no last picture.
    fresh: u32,
    // How much of the light is that of fire, from 0 by day to 1 in the night.
    flickers: f32,
}

var<immediate> told: Told;

// So many frames are put together while nothing moves, and while something does. More would be slow to follow.
const STILL: f32 = 26.0;
const MOVING: f32 = 12.0;

// Bright pixels count less, or they would flicker.
fn calm(c: vec3f) -> vec3f { return c / (1.0 + brightness(c)); }
fn wild(c: vec3f) -> vec3f { return c / max(1.0 - brightness(c), 1e-3); }

fn split(c: vec3f) -> vec3f {
    return vec3f(dot(c, vec3f(0.25, 0.5, 0.25)), dot(c, vec3f(0.5, 0.0, -0.5)), dot(c, vec3f(-0.25, 0.5, -0.25)));
}
fn join(c: vec3f) -> vec3f { return vec3f(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z); }

/// A sharp filter for the last picture, with five samples (Catmull-Rom).
fn sharp(uv: vec2f) -> vec3f {
    let size = g.output;
    let p = uv * size;
    let c = floor(p - 0.5) + 0.5;
    let f = p - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t0 = (c - 1.0) / size;
    let t3 = (c + 2.0) / size;
    let t12 = (c + w2 / w12) / size;
    var sum = textureSampleLevel(history, smooth_clamp, vec2f(t12.x, t0.y), 0.0).rgb * w12.x * w0.y;
    sum += textureSampleLevel(history, smooth_clamp, vec2f(t0.x, t12.y), 0.0).rgb * w0.x * w12.y;
    sum += textureSampleLevel(history, smooth_clamp, t12, 0.0).rgb * w12.x * w12.y;
    sum += textureSampleLevel(history, smooth_clamp, vec2f(t3.x, t12.y), 0.0).rgb * w3.x * w12.y;
    sum += textureSampleLevel(history, smooth_clamp, vec2f(t12.x, t3.y), 0.0).rgb * w12.x * w3.y;
    let all = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(sum / all, vec3f(0.0));
}

/// How much drawn pixels count that are so far away. Nine of them always have a sum of 1, and each one fades in and out as the
/// place moves on, so none of them shows as a square (a quadratic B-spline).
fn fades(apart: vec2f) -> f32 {
    let d = abs(apart);
    let outer = max(1.5 - d, vec2f(0.0));
    let w = select(0.5 * outer * outer, 0.75 - d * d, d < vec2f(0.5));
    return w.x * w.y;
}

/// How far out of its room a colour is. It is at the edge with 1.
fn far_out(off: vec3f, room: vec3f) -> f32 {
    let d = abs(off) / room;
    return max(d.x, max(d.y, d.z));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if any(vec2f(id.xy) >= g.output) { return; }
    let uv = (vec2f(id.xy) + 0.5) / g.output;
    let ratio = g.size / g.output;
    // Where this pixel of the screen is among the drawn ones, which were shifted a little.
    let at = uv * g.size;
    let middle = vec2i(floor(at + g.jitter));
    let last = vec2i(g.size) - 1;
    var sum = vec3f(0.0);
    var weight = 0.0;
    // The same with a wider filter, for what has no past.
    var soft = vec3f(0.0);
    var soft_squares = vec3f(0.0);
    var mean = vec3f(0.0);
    var squares = vec3f(0.0);
    var low = vec3f(1e9);
    var high = vec3f(-1e9);
    var nearest = -1.0;
    var closest = middle;
    var most = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let place = middle + vec2i(x, y);
            // At the edge of the picture, the last pixel stands for those beyond it.
            let q = clamp(place, vec2i(0), last);
            let c = split(calm(max(textureLoad(current, q, 0).rgb, vec3f(0.0))));
            let apart = vec2f(place) + 0.5 - g.jitter - at;
            let d = apart / max(ratio, vec2f(0.5));
            let w = exp(-2.1 * dot(d, d));
            sum += c * w;
            weight += w;
            let wide = fades(apart);
            soft += c * wide;
            soft_squares += c * c * wide;
            most = max(most, w);
            mean += c;
            squares += c * c;
            low = min(low, c);
            high = max(high, c);
            let depth = textureLoad(depth_map, q, 0);
            if depth > nearest {
                nearest = depth;
                closest = q;
            }
        }
    }
    var now = sum / weight;
    var motion = textureLoad(motion_map, closest, 0).rg;
    // Smooth between its pixels, or the edge of a fire would show them.
    let fires = vec2f(textureDimensions(fire_map));
    let fire = textureSampleLevel(fire_map, smooth_clamp, min(at / f32(g.fire_step), ceil(g.size / f32(g.fire_step)) - 0.5) / fires, 0.0);
    // Beside the edge of something before the fire, that is what counts, or the edge would get steps as large as drawn pixels.
    if fire.a > 0.35 && fire.z / fire.a < length(away(uv, max(nearest, 1e-7))) { motion = fire.xy / fire.a; }
    let before = uv - motion;
    if told.fresh == 1u || any(before < vec2f(0.0)) || any(before > vec2f(1.0)) {
        textureStore(to, id.xy, vec4f(wild(join(soft)), most));
        return;
    }
    // Colours that don't fit to what is around now belong to something that is gone.
    // When drawn pixels are larger than those of the screen, this has to change smoothly within each of them.
    let coarse = smoothstep(0.95, 0.65, ratio.x);
    mean = mix(mean / 9.0, soft, coarse);
    let spread = sqrt(max(mix(squares / 9.0, soft_squares, coarse) - mean * mean, vec3f(0.0))) * (1.0 + 0.3 * coarse);
    let pace = length(motion * g.output);
    // While nothing moves, thin leaves come and go between the drawn pixels, and the last picture knows them better.
    let most_off = mix(mix(2.4, 1.35, saturate(pace * 2.0)), 0.95, saturate(pace / 12.0));
    let least = mix(max(mean - spread * most_off, low), mean - spread * most_off, coarse);
    let top = mix(min(mean + spread * most_off, high), mean + spread * most_off, coarse);
    var old = split(calm(sharp(before)));
    let room = max((top - least) * 0.5, vec3f(1e-4));
    var out = far_out(old - mean, room);
    let still = told.flickers * saturate(1.0 - pace / 4.0) * saturate(1.0 - 2.0 * fire.a);
    if out > 1.0 && still > 0.0 {
        // Light that flickers changes all colours of a place at once, and the finer things in the last picture are still right.
        // So they move along with it, or all of them would be cut to the same value and show as squares.
        // The middle counts as much as all around it. Without it, a pattern from pixel to pixel would feed itself.
        let aside = 1.16 / g.size;
        var past = old * 0.5;
        for (var i = 0; i < 4; i++) {
            let to = vec2f(f32(i & 1), f32(i >> 1)) * 2.0 - 1.0;
            past += split(calm(textureSampleLevel(history, smooth_clamp, before + to * aside, 0.0).rgb)) * 0.125;
        }
        let change = soft - past;
        // A large change is something else that has come into view. So is much of what moves, and flames are new all the time.
        old += change * smoothstep(0.45, 0.20, abs(change.x) / max(max(mean.x, past.x), 1e-3)) * still;
        out = far_out(old - mean, room);
    }
    old = select(old, mean + (old - mean) / out, out > 1.0);
    // The nearer a drawn pixel is to this one, the more it counts. What has just come into view starts anew, so each of
    // its first frames counts as much as all before, and it is smooth after a few.
    let frames = textureSampleLevel(history, smooth_clamp, before, 0.0).a / max(out * 0.7, 1.0);
    now = mix(soft, now, smoothstep(0.5, 4.0, frames));
    // With few drawn pixels, most of the screen is far from all of them. In fire nothing lives long enough to even that out,
    // and sparks would show it as dots. So there all pixels count the same.
    // At night that is also true for sparks that fly beside it. They are much brighter than what was there before.
    let flash = told.flickers * smoothstep(0.30, 0.55, 1.0 - old.x / max(soft.x, 1e-4));
    let even = max(saturate(fire.a * 2.0), flash) * smoothstep(0.8, 0.5, ratio.x);
    now = mix(now, soft, even);
    let counts = mix(most, 0.35, even);
    let much = clamp(counts / (frames + counts) + saturate(pace / 60.0) * 0.06 + 0.10 * fire.a, 0.02, 1.0);
    textureStore(to, id.xy, vec4f(max(wild(join(mix(old, now, much))), vec3f(0.0)), min(frames + most, mix(STILL, MOVING, saturate(pace * 4.0)))));
}
