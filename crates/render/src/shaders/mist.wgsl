//use shadows
//use cloud_shadow
//use air
// Spray of waterfalls: soft pictures that drift with the wind, with a rainbow away from the sun.

@group(1) @binding(0) var depth_map: texture_depth_2d;
@group(1) @binding(1) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(2) var shade_map: texture_2d_array<f32>;
@group(1) @binding(3) var cloud_shade: texture_2d<f32>;
@group(1) @binding(4) var air: texture_3d<f32>;
@group(1) @binding(5) var<storage, read> ambient: array<vec4f, 9>;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) away: vec3f,
    @location(1) spot: vec2f,
    @location(2) @interpolate(flat) light: vec3f,
    @location(3) @interpolate(flat) sun: f32,
    @location(4) @interpolate(flat) much: f32,
    @location(5) @interpolate(flat) luck: f32,
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, @location(0) p: vec3f, @location(1) size: f32, @location(2) much: f32, @location(3) luck: f32) -> Seen {
    let corner = vec2f(f32(i == 1u || i == 2u || i == 4u), f32(i == 2u || i == 4u || i == 5u)) * 2.0 - 1.0;
    // It rises, drifts away and gets thinner.
    let age = fract(g.time * 0.13 + luck);
    let drift = vec3f(g.wind.x * 0.10, 0.35, g.wind.y * 0.10) * age * size;
    let middle = from_eye(p) + drift;
    let far = length(middle);
    let side = normalize(cross(vec3f(0.0, 1.0, 0.0), middle / far + vec3f(1e-4, 0.0, 0.0)));
    let up = cross(middle / far, side);
    let wide = size * (0.65 + 0.7 * age);
    var seen: Seen;
    seen.away = middle + (side * corner.x + up * corner.y) * wide;
    seen.clip = g.clip * vec4f(seen.away, 1.0);
    seen.spot = corner;
    seen.sun = mountain_shadow(middle + g.eye) * cloud_shadow(middle + g.eye);
    seen.light = ambient_on(vec3f(0.0, 1.0, 0.0));
    // Nobody wants the whole screen full of it, and it costs time.
    seen.much = much * sin(age * PI) * smoothstep(size * 0.4, size * 1.6, far) * smoothstep(7000.0, 4000.0, far);
    seen.luck = luck;
    if seen.much < 0.003 { seen.clip = vec4f(0.0, 0.0, -1.0, 1.0); }
    return seen;
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4f {
    // Here it would lie in front of the water.
    if g.under > 0.0 { discard; }
    let round = 1.0 - dot(seen.spot, seen.spot);
    if round <= 0.0 { discard; }
    let far = length(seen.away);
    let way = seen.away / far;
    let uv = seen.clip.xy / g.size;
    let gap = g.near / max(textureLoad(depth_map, vec2u(seen.clip.xy), 0), 1e-7) - seen.clip.w;
    let q = seen.spot * 0.17 + vec2f(seen.luck * 7.0, seen.luck * 13.0 + g.time * 0.016);
    let lumps = textureSampleLevel(noise_map, smooth_repeat, q, 1.0);
    let small = textureSampleLevel(noise_map, smooth_repeat, q * 3.1 + 0.37, 1.0);
    // The rim is ragged, not a circle.
    let shape = smoothstep(0.0, 0.75, round * 1.15 + (lumps.r * 0.7 + small.b * 0.5 - 0.95) * 1.3);
    let low = smoothstep(-0.3, 3.0, seen.away.y + g.eye.y);
    let alpha = saturate(seen.much * shape * smoothstep(0.0, 0.6, round) * low * smoothstep(0.0, 4.0, gap));
    let along = dot(way, g.to_light);
    let sun = g.light * seen.sun;
    var light = (sun * (0.55 + 1.6 * pow(saturate(along), 5.0)) + seen.light) / PI * 0.75;
    // Drops send colours back at 41 to 42 degrees around the shadow of the eye.
    let angle = degrees(acos(clamp(-along, -1.0, 1.0)));
    let bow = exp(-square_of((vec3f(angle) - vec3f(42.3, 41.3, 40.4)) / 0.75));
    light += sun * bow * 0.16;
    return vec4f(through_air(light, uv, far) * alpha, 1.0 - alpha);
}

fn square_of(x: vec3f) -> vec3f { return x * x; }
