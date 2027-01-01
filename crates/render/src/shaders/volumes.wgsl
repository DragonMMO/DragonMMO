//use shared
//use air
//use boxes
//use jets
//use lamps
// Boxes with something inside that the card looks through, at half the size of the picture if there are many: flames, smoke, breath and
// balls of fire. Here is what all of them need: the sides of the boxes, and the part of a ray that is worth a look.

@group(1) @binding(0) var<storage, read> boxes: array<Box>;
@group(1) @binding(1) var flame_map: texture_2d<f32>;
@group(1) @binding(2) var noise: texture_3d<f32>;
@group(1) @binding(3) var depth_map: texture_depth_2d;
@group(1) @binding(4) var air: texture_3d<f32>;
@group(1) @binding(5) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(6) var<storage, read> exposure: vec4f;
@group(1) @binding(7) var<storage, read> jets: array<End>;
@group(1) @binding(8) var<storage, read> lamps: array<vec4f, 34>;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) which: u32,
    // Light of all fire around it, from all sides.
    @location(1) @interpolate(flat) around: vec3f,
}

/// The six sides of a box, facing inwards, so that it is also there for an eye inside it.
@vertex
fn vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) which: u32) -> Seen {
    let side = i / 6u;
    var corners = array<vec2f, 6>(vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0), vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0));
    var c = corners[i % 6u];
    if side >= 3u { c = c.yx; }
    let out = select(0.0, 1.0, side >= 3u);
    var p = vec3f(out, c);
    if side % 3u == 1u { p = vec3f(c.y, out, c.x); } else if side % 3u == 2u { p = vec3f(c, out); }
    let box = boxes[which];
    // Columns of smoke are high, and only their feet are near the fire.
    let around = glow_in(mix(box.low, box.high, vec3f(0.5, 0.3, 0.5)));
    return Seen(g.clip * vec4f(from_eye(mix(box.low, box.high, p)), 1.0), which, around);
}

struct Flame {
    // Of a flame, or how brightly smoke is lit.
    heat: f32,
    // How much light it stops per metre.
    thick: f32,
}

struct Drawn {
    // Light, and how much it covers.
    @location(0) light: vec4f,
    // How it moved on the screen and how far away it is, both times how much it covers, and that.
    @location(1) motion: vec4f,
}

/// A way from the eye, and the metres between which there may be something on it. There is nothing if `end` is not
/// behind `begin`.
struct Ray {
    way: vec3f,
    begin: f32,
    end: f32,
}

/// What a pixel sees of a box in front of everything solid.
fn ray_into(clip: vec4f, box: Box) -> Ray {
    let pixel = fire_pixel(vec2u(clip.xy));
    let depth = textureLoad(depth_map, pixel, 0);
    let behind = away((vec2f(pixel) + 0.5) / g.size, max(depth, 1e-7));
    let way = normalize(behind);
    let a = from_eye(box.low) / way;
    let b = from_eye(box.high) / way;
    let low = min(a, b);
    let high = max(a, b);
    let begin = max(max(low.x, max(low.y, low.z)), 0.15);
    let end = min(min(high.x, min(high.y, high.z)), select(length(behind), 1e6, depth == 0.0));
    return Ray(way, begin, end);
}

/// Only what lies in a ball.
fn in_round(ray: Ray, middle: vec3f, radius: f32) -> Ray {
    let o = g.eye - middle;
    let half = dot(o, ray.way);
    let under = half * half - dot(o, o) + radius * radius;
    if under <= 0.0 { return Ray(ray.way, 0.0, 0.0); }
    return Ray(ray.way, max(ray.begin, -half - sqrt(under)), min(ray.end, -half + sqrt(under)));
}

/// Only what lies between the planes at both ends of a piece of a chain, and near its middle. The last piece is round.
fn in_piece(ray: Ray, one: End, two: End, reach: f32) -> Ray {
    let most = select(0.0, reach, two.size < 0.0);
    let ends = vec2f(dot(g.eye - one.at, one.along), dot(two.at - g.eye, two.along) + most);
    let paces = vec2f(dot(ray.way, one.along), -dot(ray.way, two.along));
    var begin = ray.begin;
    var end = ray.end;
    for (var i = 0; i < 2; i++) {
        let to = -ends[i] / select(paces[i], 1e-6, abs(paces[i]) < 1e-6);
        if paces[i] > 0.0 { begin = max(begin, to); } else { end = min(end, to); }
    }
    let along = normalize(two.at - one.at + one.along * 1e-3);
    let o = cross(g.eye - one.at, along);
    let d = cross(ray.way, along);
    let across = dot(d, d);
    let half = dot(o, d);
    let under = half * half - across * (dot(o, o) - reach * reach);
    if under <= 0.0 { return Ray(ray.way, 0.0, 0.0); }
    begin = max(begin, (-half - sqrt(under)) / max(across, 1e-6));
    end = min(end, (-half + sqrt(under)) / max(across, 1e-6));
    return Ray(ray.way, begin, end);
}

/// What a pixel gets: light, how much is left of what is behind, and the metres to it times how much that covers.
/// It moves with so many metres per second, and `moves` says how much that counts.
fn drawn(ray: Ray, light: vec3f, left: f32, mean: f32, pace: vec3f, moves: f32) -> Drawn {
    let covers = 1.0 - left;
    let now = ray.way * mean / covers;
    let rose = pace * (g.time - g.last_time);
    let motion = moved(g.steady * vec4f(now, 1.0), g.before * vec4f(now - rose, 1.0));
    return Drawn(vec4f(light, covers), vec4f(motion * covers, mean, covers) * moves);
}
