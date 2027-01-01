//use cloud_body
//use sky
//use air
// Clouds along the way of each pixel, at half the size of the picture. Old frames are used again.

@group(1) @binding(0) var cloud_map: texture_2d<f32>;
@group(1) @binding(1) var lumps: texture_3d<f32>;
@group(1) @binding(2) var depth_map: texture_2d<f32>;
@group(1) @binding(3) var sky: texture_2d<f32>;
@group(1) @binding(4) var air: texture_3d<f32>;
@group(1) @binding(5) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(6) var history: texture_2d<f32>;
@group(1) @binding(7) var old_far: texture_2d<f32>;
@group(1) @binding(8) var to: texture_storage_2d<rgba16float, write>;
@group(1) @binding(9) var to_far: texture_storage_2d<r32float, write>;

const STEPS: i32 = 48;
const LOST: f32 = 0.055;
const FARTHEST: f32 = 42000.0;

var<immediate> fresh: u32;

fn hg(c: f32, k: f32) -> f32 { return (1.0 - k * k) / (4.0 * PI * pow(1.0 + k * k - 2.0 * k * c, 1.5)); }

/// How much sun gets to a point in a cloud: thin parts shine, and thick ones scatter it many times.
fn sun_in(p: vec3f, c: f32) -> f32 {
    var sum = 0.0;
    var t = 9.0;
    var step = 18.0;
    for (var i = 0; i < 6; i++) {
        sum += max(cloud_at(p + g.to_light * t, select(0, 1, i < 3)), 0.0) * step;
        step *= 1.7;
        t += step;
    }
    let deep = sum * LOST;
    var light = 0.0;
    var a = 1.0;
    var b = 1.0;
    for (var i = 0; i < 4; i++) {
        light += a * exp(-deep * b) * (0.72 * hg(c * 1.0, 0.72 * b) + 0.28 * hg(c, -0.18 * b));
        a *= 0.58;
        b *= 0.34;
    }
    return light;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(to);
    if any(id.xy >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
    let ray = away(uv, 0.5);
    let way = normalize(ray);
    let depth = textureLoad(depth_map, id.xy, 0).r;
    let solid = select(length(away(uv, max(depth, 1e-7))), 1e9, depth == 0.0);

    // The part of the way in the layer of clouds.
    let low = (g.cloud_base - g.eye.y) / way.y;
    let high = (g.cloud_base + THICK - g.eye.y) / way.y;
    var start = max(min(low, high), 0.0);
    var end = min(max(low, high), min(solid, FARTHEST));
    if abs(way.y) < 1e-4 {
        start = 0.0;
        end = select(0.0, min(solid, FARTHEST), g.eye.y > g.cloud_base && g.eye.y < g.cloud_base + THICK);
    }
    var light = vec3f(0.0);
    var left = 1.0;
    var far = 0.0;
    var weight = 0.0;
    if end > start && start < FARTHEST {
        let c = dot(way, g.to_light);
        let above = ambient_on(vec3f(0.0, 1.0, 0.0)) / (4.0 * PI);
        let top = above * 2.3;
        // Light from the land and from the sky around the cloud.
        let bottom = ambient_on(vec3f(0.0, -1.0, 0.0)) / (4.0 * PI) * 0.7 + above * 0.80;
        // Steps get longer with distance, and where there is nothing.
        let noise = grain(vec2f(id.xy));
        // Never longer than twice, or edges would get grainy.
        let coarse = max(48.0 / f32(STEPS), min(48.0 / f32(STEPS) * g.coarse, 2.0));
        var t = start + max(18.0, start * 0.013) * coarse * noise;
        // Metres of the last leap through clear air, and how much of it is searched again.
        var leap = 0.0;
        var again = 0.0;
        for (var i = 0; i < STEPS * 5 && t < end && left > 0.02; i++) {
            let step = max(18.0, t * 0.013) * coarse;
            let p = g.eye + way * t;
            let d = cloud_at(p, select(select(1, 2, t < 16000.0), 3, t < 3500.0));
            if d <= 0.0 {
                leap = select(max(step, -d * 220.0), step, again > 0.0);
                again -= leap;
                t += leap;
                continue;
            }
            if leap > step * 1.2 {
                // It went past the edge of a cloud, so back to where the air was clear.
                t -= leap - step * noise;
                again = leap;
                leap = 0.0;
                continue;
            }
            let lost = d * LOST;
            let after = exp(-lost * step);
            let h = saturate((p.y - g.cloud_base) / THICK * 2.2);
            // Where a cloud bulges down, less light from the sky gets around it.
            let q = p - vec3f(g.drift.x, g.time * -1.2, g.drift.y);
            let bulge = textureSampleLevel(lumps, smooth_repeat, q.zxy / 830.0, 0.0).g;
            let sent = g.light * sun_in(p, c) * 2.7 + mix(bottom * mix(0.55, 1.35, bulge), top, h);
            light += left * sent * vec3f(0.96, 1.0, 1.07) * (1.0 - after);
            far += t * left * (1.0 - after);
            weight += left * (1.0 - after);
            left *= after;
            t += step;
        }
    }
    far = select(FARTHEST, far / weight, weight > 0.0);
    if weight > 0.0 {
        // Haze in front of the cloud, for the part that it covers.
        let hazy = through_air(light / weight, uv, far);
        let horizon = textureSampleLevel(sky, smooth_repeat, sky_uv(way, eye_height()), 0.0).rgb;
        light = mix(hazy, horizon, smoothstep(14000.0, FARTHEST, far)) * weight;
    }
    var now = vec4f(light, left);
    if fresh == 0u {
        let still = vec4f(way * far, 1.0);
        let q = uv - moved(g.steady * still, g.before * still);
        if all(q > vec2f(0.0)) && all(q < vec2f(1.0)) {
            let old = textureSampleLevel(history, smooth_clamp, q, 0.0);
            let was = textureSampleLevel(old_far, sharp_clamp, q, 0.0).r;
            // Something solid was there before.
            let hidden = was < min(solid, FARTHEST) * 0.5;
            // What was there before can be nearer or farther than what is there now, and so have moved
            // to another place in this picture. Without this, clouds leave trails.
            let there = vec4f(way * was, 1.0);
            let strayed = length((uv - moved(g.steady * there, g.before * there) - q) * vec2f(size));
            let much = max(select(0.11, 0.5, hidden), smoothstep(0.4, 2.0, strayed));
            now = mix(old, now, much);
        }
    }
    textureStore(to, id.xy, now);
    textureStore(to_far, id.xy, vec4f(min(solid, far), 0.0, 0.0, 0.0));
}
