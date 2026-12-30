//use ground
// Meshes of their own: the cave, which is the first body, and the rock blocks.

struct Body {
    // Metres from the eye, now and in the last frame.
    now: vec3f,
    before: vec3f,
}

@group(1) @binding(0) var<storage, read> bodies: array<Body>;

struct Point {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) shade: f32,
}

var<immediate> view: u32;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) away: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) body: u32,
    @location(3) now: vec4f,
    @location(4) before: vec4f,
    @location(5) shade: f32,
}

@vertex
fn vertex(point: Point, @builtin(instance_index) i: u32) -> Seen {
    let body = bodies[i];
    let away = body.now + point.position;
    var seen: Seen;
    seen.clip = g.clip * vec4f(away, 1.0);
    seen.away = away;
    seen.normal = point.normal;
    seen.body = i;
    seen.now = g.steady * vec4f(away, 1.0);
    seen.before = g.before * vec4f(body.before + point.position, 1.0);
    seen.shade = point.shade;
    return seen;
}

@vertex
fn shadow(point: Point, @builtin(instance_index) i: u32) -> @builtin(position) vec4f {
    return g.shadow_clip[view] * vec4f(bodies[i].now + point.position, 1.0);
}

@fragment
fn fragment(seen: Seen) -> Written {
    let p = seen.away + g.eye;
    let n = normalize(seen.normal);
    let dx = dpdx(seen.away) * finer();
    let dy = dpdy(seen.away) * finer();
    var s: Surface;
    if seen.body == 0 {
        s = den(p, n, dx, dy, seen.shade);
    } else {
        s = block(p, n, dx, dy, seen.shade);
    }
    return write(s, moved(seen.now, seen.before));
}
