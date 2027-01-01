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

/// Metres from the middle of a column of smoke to where nothing is left of it, so far above its foot. See `in_smoke`.
fn column_wide(box: Box, up: f32) -> f32 { return (box.b.y + up * 0.27) * 1.3; }

/// How far the middle of a column moves for each metre that it rises.
fn column_leans() -> vec3f { return vec3f(g.wind.x, 0.0, g.wind.y) * (0.6 / 3.2); }

/// Three directions at right angles. The third is the third side of a hand whose first is `along`.
fn turned(along: vec3f, across: vec3f) -> mat3x3f {
    let side = cross(along, across);
    let u = select(normalize(cross(along, vec3f(0.3, 0.9, 0.3))), normalize(side), dot(side, side) > 1e-6);
    return mat3x3f(along, u, cross(along, u));
}

/// A corner of a box, next to the eye. `p` is from 0 to 1. Where only a part of the box has something in it, this lies close
/// around that part, because every pixel of a box costs something, also if nothing is there. Boxes of a breath overlap many
/// times if they all stand square to the world.
fn corner(box: Box, p: vec3f) -> vec3f {
    let half = (box.high - box.low) * 0.5;
    let middle = from_eye(box.low + half);
    if box.page == SMOKE {
        // A column leans with the wind.
        let up = p.y * box.a.w;
        let n = normalize(middle.xz + vec2f(1e-3, 0.0));
        let to = (p.xz * 2.0 - 1.0) * (column_wide(box, up) * 1.01);
        return from_eye(vec3f(box.a.x, box.a.y + up, box.a.z)) + vec3f(n.x, 0.0, n.y) * to.x + vec3f(-n.y, 0.0, n.x) * to.y + column_leans() * up;
    }
    if box.page == SOOT || box.page == SPLASH {
        // These are round, so their box may face the eye.
        let sides = turned(normalize(middle + vec3f(0.0, 1e-3, 0.0)), vec3f(0.0, 1.0, 0.0));
        return middle + sides * ((p * 2.0 - 1.0) * half.x * 1.01);
    }
    if box.page == JET || box.page == TRAIL {
        let one = jets[u32(box.a.x)];
        let two = jets[u32(box.a.x) + 1u];
        let way = two.at - one.at;
        let long = length(way);
        // As in `in_piece`.
        let along = normalize(way + one.along * 1e-3);
        let wide = (half.x - 0.5 * abs(way.x)) * 1.01;
        // The cuts at both ends lean, so they reach farther at the edge.
        let straight = max(vec2f(dot(one.along, along), dot(two.along, along)), vec2f(0.05));
        let lean = wide * sqrt(max(1.0 - straight * straight, vec2f(0.0))) / straight;
        let most = select(0.0, wide, two.size < 0.0) / straight.y;
        // Never farther than the box itself.
        let whole = dot(abs(along), half);
        let begin = max(-lean.x, 0.5 * long - whole);
        let end = min(long + lean.y + most, 0.5 * long + whole);
        let first = from_eye(one.at);
        let sides = turned(along, first + along * 0.5 * long);
        return first + sides * vec3f(mix(begin, end, p.x), (p.yz * 2.0 - 1.0) * wide);
    }
    return middle + (p * 2.0 - 1.0) * half;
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
    return Seen(g.clip * vec4f(corner(box, p), 1.0), which, around);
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

/// Only what lies in a column of smoke.
fn in_column(ray: Ray, box: Box) -> Ray {
    let leans = column_leans().xz;
    let up = g.eye.y - box.a.y;
    let o = g.eye.xz - box.a.xz - leans * up;
    let d = ray.way.xz - leans * ray.way.y;
    let wide = column_wide(box, up);
    let wider = column_wide(box, 1.0) - column_wide(box, 0.0);
    let grows = wider * ray.way.y;
    let across = dot(d, d) - grows * grows;
    // Nearly along it. Then the box is enough.
    if across < 1e-4 { return ray; }
    let half = dot(o, d) - wide * grows;
    let under = half * half - across * (dot(o, o) - wide * wide);
    if under <= 0.0 { return Ray(ray.way, 0.0, 0.0); }
    return Ray(ray.way, max(ray.begin, (-half - sqrt(under)) / across), min(ray.end, (-half + sqrt(under)) / across));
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
