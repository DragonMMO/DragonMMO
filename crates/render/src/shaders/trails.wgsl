//use shadows
//use cloud_shadow
//use air
// Threads of mist behind the tips of wings. Each one is a line of places, and between two of these is a strip that always
// faces the eye.

@group(1) @binding(0) var depth_map: texture_depth_2d;
@group(1) @binding(1) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(2) var shade_map: texture_2d_array<f32>;
@group(1) @binding(3) var cloud_shade: texture_2d<f32>;
@group(1) @binding(4) var air: texture_3d<f32>;
@group(1) @binding(5) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(6) var<storage, read> places: array<Place>;

struct Place {
    // From the eye.
    at: vec3f,
    age: f32,
    wide: f32,
    much: f32,
    along: f32,
    thread: u32,
}

// The same number is in `trails.rs`.
const GONE: f32 = 1.3;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) away: vec3f,
    // From one edge to the other, and metres along the thread.
    @location(1) spot: vec2f,
    @location(2) much: f32,
    @location(3) age: f32,
    @location(4) wide: f32,
    @location(5) deep: f32,
    @location(6) @interpolate(flat) light: vec3f,
    @location(7) @interpolate(flat) sun: f32,
    @location(8) @interpolate(flat) thread: f32,
}

// Where the mist of a place is by now. The air there still turns, so the line gets wavy.
fn drifts(place: Place) -> vec3f {
    let own = f32(place.thread) * 1.7;
    let a = place.along;
    let waves = vec3f(sin(a * 0.9 + own) + 0.5 * sin(a * 2.3 + 2.0 * own), cos(a * 1.1 + 3.0 * own) + 0.5 * sin(a * 2.7 + own),
        sin(a * 0.8 + 5.0 * own) + 0.5 * cos(a * 2.1 + own));
    let t = place.age;
    return place.at + waves * (0.9 * place.wide * t * (0.4 + t)) + vec3f(g.wind.x, 0.0, g.wind.y) * 0.16 * t * saturate(t);
}

fn wide_now(place: Place) -> f32 {
    return place.wide * (0.55 + 2.6 * (1.0 - exp(-2.4 * place.age)));
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) which: u32) -> Seen {
    let corner = vec2f(f32(i == 1u || i == 2u || i == 4u) * 2.0 - 1.0, f32(i == 2u || i == 4u || i == 5u));
    var seen: Seen;
    seen.clip = vec4f(0.0, 0.0, -1.0, 1.0);
    let count = arrayLength(&places);
    let own = which + u32(corner.y);
    if places[which].thread != places[which + 1u].thread { return seen; }
    let place = places[own];
    if place.age > GONE { return seen; }
    // The way of the line at this place, from its neighbours.
    var before = own;
    if own > 0u && places[own - 1u].thread == place.thread { before = own - 1u; }
    var after = own;
    if own + 1u < count && places[own + 1u].thread == place.thread { after = own + 1u; }
    let at = drifts(place);
    let along = normalize(drifts(places[after]) - drifts(places[before]) + vec3f(1e-5, 0.0, 0.0));
    let far = length(at);
    let way = at / max(far, 1e-3);
    let across = cross(along, way);
    let turned = length(across);
    // Never smaller than a pixel, but fainter instead.
    let size = wide_now(place);
    let wide = max(size, 0.8 * far / g.focal);
    seen.away = at + across / max(turned, 0.05) * (corner.x * wide);
    seen.clip = g.clip * vec4f(seen.away, 1.0);
    seen.deep = seen.clip.w;
    seen.spot = vec2f(corner.x, place.along);
    // Whoever looks along a thread sees more of it, but it must never fill the picture. Close to the eye it is hardly there.
    seen.much = place.much * size / wide * smoothstep(0.02, 0.35, turned) * smoothstep(12.0 * place.wide, 130.0 * place.wide, far);
    seen.age = place.age;
    seen.wide = wide;
    seen.light = ambient_on(vec3f(0.0, 1.0, 0.0));
    // The same for both ends, and from a stretch of the thread: mist hands light on, so the shadow of a thin tail doesn't cut it.
    let middle = places[which].at;
    var sun = 0.0;
    var many = 0.0;
    for (var i = -6; i <= 6; i += 2) {
        let near = i32(which) + i;
        if near < 0 || near >= i32(count) || places[max(near, 0)].thread != place.thread { continue; }
        sun += sun_on(places[near].at, vec3f(0.0, 1.0, 0.0), false, vec2f(f32(near), 3.0), 1);
        many += 1.0;
    }
    seen.sun = sun / max(many, 1.0) * cloud_shadow(middle + g.eye);
    seen.thread = f32(place.thread % 64u);
    return seen;
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4f {
    let far = length(seen.away);
    let way = seen.away / far;
    let round = 1.0 - seen.spot.x * seen.spot.x;
    let gap = g.near / max(textureLoad(depth_map, vec2u(seen.clip.xy), 0), 1e-7) - seen.deep;
    // It is dense at first, then it falls apart into shreds.
    let old = saturate(seen.age / GONE);
    let q = vec2f(seen.spot.y * 0.055, seen.spot.x * 0.05 + seen.thread * 0.37) + seen.age * 0.04;
    let lumps = textureSampleLevel(noise_map, smooth_repeat, q, 0.0);
    // Long fibres, which it is spun from.
    let fine = textureSampleLevel(noise_map, smooth_repeat, vec2f(q.x * 2.7, q.y + seen.spot.x * 0.16) + 0.37, 0.0);
    let shreds = lumps.r * 0.55 + fine.b * 0.45;
    let holds = smoothstep(0.18 + 0.62 * old, 0.80 + 0.55 * old, shreds + 0.25 * round);
    let fades = smoothstep(0.0, 0.02, seen.age) * (1.0 - old) * square(1.0 - old);
    let alpha = saturate(0.44 * seen.much * fades * holds * round * round * round * smoothstep(0.0, 0.5, gap));
    if alpha < 0.002 { discard; }
    // Fine drops send most of the light on, so it is bright against the sun.
    let to_sun = saturate(dot(way, g.to_light));
    let lit = g.light * seen.sun * (0.45 + 0.9 * pow(to_sun, 6.0)) + seen.light * 0.7;
    let light = vec3f(0.86, 0.89, 0.92) / PI * lit;
    return vec4f(through_air(light, seen.clip.xy / g.size, far) * alpha, 1.0 - alpha);
}
