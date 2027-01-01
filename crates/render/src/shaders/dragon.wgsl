//use shared
//use surface
// Dragons, sheep, deer and trout: skin that follows bones. The young are a blend of a hatchling or a lamb and an adult.

struct Body {
    // From the eye to the animal, and its first bone. Then the same in the last frame.
    away: vec3f,
    bones: u32,
    away_before: vec3f,
    bones_before: u32,
    // 1 for a hatchling, and 0 for an adult.
    young: f32,
    // What fire did to it: 0 for nothing, 1 for well done, and 2 for burnt.
    toasted: f32,
    // 1 if some of its bones have soot.
    sooty: f32,
    unused: f32,
}

struct Bone {
    // Rows of the matrix from the model to metres around the animal.
    placed: mat3x4f,
    // How black the skin there is, from 0 to 1. The rest is unused.
    soot: vec4f,
}

@group(1) @binding(0) var<storage, read> bones: array<Bone>;
@group(1) @binding(1) var<storage, read> bodies: array<Body>;
// The bodies that each view shows. The number of an instance is a place in here.
@group(1) @binding(2) var<storage, read> lists: array<u32>;
@group(1) @binding(3) var colors: texture_2d<f32>;
@group(1) @binding(4) var normals: texture_2d<f32>;
// Occlusion, roughness, and light that shines through.
@group(1) @binding(5) var surfaces: texture_2d<f32>;
// The same for a hatchling.
@group(1) @binding(6) var young_colors: texture_2d<f32>;
@group(1) @binding(7) var young_normals: texture_2d<f32>;
@group(1) @binding(8) var young_surfaces: texture_2d<f32>;

struct Now {
    view: u32,
    // Half the width of the pupil in the pictures of an adult and of a hatchling. 0 if this is no eye.
    grown_pupil: f32,
    young_pupil: f32,
}

var<immediate> now: Now;

struct Point {
    @location(0) position: vec3f,
    @location(1) normal: vec2f,
    @location(2) uv: vec2f,
    @location(3) bones: vec4u,
    @location(4) weights: vec4f,
    @location(5) young_position: vec3f,
    @location(6) young_normal: vec2f,
}

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) away: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) now: vec4f,
    @location(4) before: vec4f,
    // On the model at rest, in metres.
    @location(5) model: vec3f,
    // How young it is, and what fire did to it.
    @location(6) @interpolate(flat) own: vec2f,
    @location(7) soot: f32,
}

fn placed(point: Point, first: u32) -> mat3x4f {
    var all = bones[first + point.bones.x].placed * point.weights.x;
    for (var i = 1u; i < 4u; i++) {
        if point.weights[i] > 0.0 { all += bones[first + point.bones[i]].placed * point.weights[i]; }
    }
    return all;
}

fn sooty(point: Point, first: u32) -> f32 {
    var all = 0.0;
    for (var i = 0u; i < 4u; i++) { all += bones[first + point.bones[i]].soot.x * point.weights[i]; }
    return all;
}

fn shape(point: Point, young: f32) -> vec4f {
    return vec4f(mix(point.position, point.young_position, young), 1.0);
}

@vertex
fn vertex(point: Point, @builtin(instance_index) place: u32) -> Seen {
    let body = bodies[lists[place]];
    let bone = placed(point, body.bones);
    let at = shape(point, body.young);
    let away = body.away + at * bone;
    var seen: Seen;
    seen.clip = g.clip * vec4f(away, 1.0);
    seen.away = away;
    let normal = mix(unpack_direction(point.normal), unpack_direction(point.young_normal), body.young);
    seen.normal = normalize(vec4f(normal, 0.0) * bone);
    seen.uv = point.uv;
    seen.model = at.xyz;
    seen.now = g.steady * vec4f(away, 1.0);
    seen.before = g.before * vec4f(body.away_before + at * placed(point, body.bones_before), 1.0);
    seen.own = vec2f(body.young, body.toasted);
    seen.soot = 0.0;
    if body.sooty > 0.0 { seen.soot = sooty(point, body.bones); }
    return seen;
}

@vertex
fn shadow(point: Point, @builtin(instance_index) place: u32) -> @builtin(position) vec4f {
    let body = bodies[lists[place]];
    return g.shadow_clip[now.view] * vec4f(body.away + shape(point, body.young) * placed(point, body.bones), 1.0);
}

// Pupils narrow to slits with age. This squeezes the picture of an eye sideways, so that a pupil that
// is `own` wide has the width for this age. Both pictures then show the same pupil, and it stays sharp.
fn squeezed(uv: vec2f, own: f32, age: f32) -> vec2f {
    if now.grown_pupil == 0.0 { return uv; }
    let wide = mix(now.grown_pupil, now.young_pupil, age);
    let iris = 0.27;
    let x = abs(uv.x - 0.5);
    var there = x;
    if x < wide {
        there = x * own / wide;
    } else if x < iris {
        there = own + (x - wide) * (iris - own) / (iris - wide);
    }
    return vec2f(0.5 + there * sign(uv.x - 0.5), uv.y);
}

fn blend(grown: texture_2d<f32>, young: texture_2d<f32>, uv: vec2f, age: f32) -> vec4f {
    let old = textureSample(grown, fine_repeat, squeezed(uv, now.grown_pupil, age));
    // The next pixel may belong to an animal of another age, so this comes before the question.
    let at = squeezed(uv, now.young_pupil, age);
    let dx = dpdx(at);
    let dy = dpdy(at);
    if age < 0.001 { return old; }
    return mix(old, textureSampleGrad(young, fine_repeat, at, dx, dy), age);
}

// Fleece turns brown in patches, and then black. Fat makes it shine in between.
fn toast(s: ptr<function, Surface>, p: vec3f, toasted: f32) {
    let patches = 0.6 * value_noise(p.xz * 7.0 + p.y * 5.0) + 0.4 * value_noise(p.zy * 21.0 + p.x * 9.0);
    let done = smoothstep(0.0, 0.45, toasted - 0.5 * patches);
    let burnt = smoothstep(0.0, 0.5, toasted - 1.0 - 0.5 * patches);
    let light = dot((*s).albedo, vec3f(0.3, 0.6, 0.1));
    let brown = mix(vec3f(0.10, 0.036, 0.012), vec3f(0.36, 0.17, 0.055), saturate(light * 1.6)) * (0.65 + 0.7 * patches);
    (*s).albedo = mix(mix((*s).albedo, brown, done), vec3f(0.013, 0.011, 0.010) * (0.6 + patches), burnt);
    (*s).roughness = mix(mix((*s).roughness, 0.48, done), 0.92, burnt);
}

// Fire blackens skin in patches. Scales in the middle of them are dull, and at their edge only brown.
fn blacken(s: ptr<function, Surface>, p: vec3f, soot: f32) {
    let patches = 0.55 * value_noise(p.xz * 3.1 + p.y * 2.3) + 0.30 * value_noise(p.zy * 8.7 + p.x * 5.1) + 0.15 * value_noise(p.xy * 27.0 + p.z * 11.0);
    let much = smoothstep(0.0, 0.42, soot * 1.45 - patches);
    let singed = smoothstep(-0.22, 0.12, soot * 1.45 - patches);
    let brown = (*s).albedo * vec3f(0.62, 0.50, 0.42);
    (*s).albedo = mix(mix((*s).albedo, brown, singed), vec3f(0.016, 0.014, 0.013) * (0.6 + patches), much * 0.92);
    (*s).roughness = mix((*s).roughness, 0.88, much);
}

@fragment
fn fragment(seen: Seen, @builtin(front_facing) front: bool) -> Written {
    let young = seen.own.x;
    let surface = blend(surfaces, young_surfaces, seen.uv, young);
    var n = normalize(seen.normal);
    // Wings are thin: from below their upper side is seen from inside.
    if !front { n = -n; }
    // The ways of u and v on the surface, from the picture itself.
    let px = dpdx(seen.away);
    let py = dpdy(seen.away);
    let dx = dpdx(seen.uv);
    let dy = dpdy(seen.uv);
    let a = cross(py, n);
    let b = cross(n, px);
    let t = a * dx.x + b * dy.x;
    let u = a * dx.y + b * dy.y;
    let size = max(dot(t, t), dot(u, u));
    if size > 1e-20 {
        let bumps = blend(normals, young_normals, seen.uv, young).xy * 2.0 - 1.0;
        let bent = n + (t * bumps.x - u * bumps.y) * inverseSqrt(size) * sign(dot(cross(px, py), n) + 1e-30);
        n = normalize(bent);
    }
    var s: Surface;
    s.albedo = blend(colors, young_colors, seen.uv, young).rgb;
    s.normal = n;
    s.roughness = surface.g;
    s.occlusion = surface.r;
    // 1 stands for the skin of wings, and leaves have less.
    s.transmission = step(0.35, surface.b);
    if seen.own.y > 0.0 { toast(&s, seen.model, seen.own.y); }
    if seen.soot > 0.004 { blacken(&s, seen.model, seen.soot); }
    return write(s, moved(seen.now, seen.before));
}
