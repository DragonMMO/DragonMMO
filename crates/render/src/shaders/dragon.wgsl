//use shared
//use surface
//use coat
// Dragons, sheep, deer and trout: skin that follows bones. The young are a blend of a hatchling or a lamb and an adult.
// Each dragon has corners and colours of its own.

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
    // The place of its first wound among the bones, and in the upper 8 bits how many it has.
    wounds: u32,
    // Its first corner in `shapes`, or NONE if it looks like the model.
    corners: u32,
}

struct Bone {
    // Rows of the matrix from the model to metres around the animal.
    placed: mat3x4f,
    // How black the skin there is, from 0 to 1. The rest is unused.
    soot: vec4f,
}
// Wounds have the size of a bone, too. In `placed` they have their middle and half their length, the way of the claws and
// the gap between two of them, and the way out of the skin and how fresh they are, all on the model at rest. In `soot`
// they have another number for each.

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
// For dragons, `colors` only has light and dark, and these say where something is.
@group(1) @binding(9) var places: texture_2d<f32>;
@group(1) @binding(10) var fields: texture_2d<f32>;
@group(1) @binding(11) var cells: texture_2d<f32>;
// Position and packed normal of each corner, for each dragon with a shape of its own.
@group(1) @binding(12) var<storage, read> shapes: array<vec4u>;
// In the order of the bodies.
@group(1) @binding(13) var<storage, read> coats: array<Coat>;


struct Now {
    view: u32,
    // Half the width of the pupil in the pictures of an adult and of a hatchling. 0 if this is no eye.
    grown_pupil: f32,
    young_pupil: f32,
    // 0 if the picture has all colours. Else it is a dragon, and this is its skin, a wing, horn or an eye.
    kind: u32,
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
    // How young it is, what fire did to it, and how many metres one of the model is.
    @location(6) @interpolate(flat) own: vec3f,
    @location(7) soot: f32,
    // The first of its wounds, and the one after the last.
    @location(8) @interpolate(flat) wounds: vec2u,
    // Its place in `coats`.
    @location(9) @interpolate(flat) coat: u32,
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

struct Rest {
    at: vec4f,
    normal: vec3f,
}

fn at_rest(point: Point, i: u32, body: Body) -> Rest {
    if body.corners != NONE {
        let own = shapes[body.corners + i];
        return Rest(vec4f(bitcast<vec3f>(own.xyz), 1.0), unpack_direction(unpack2x16snorm(own.w)));
    }
    let normal = mix(unpack_direction(point.normal), unpack_direction(point.young_normal), body.young);
    return Rest(vec4f(mix(point.position, point.young_position, body.young), 1.0), normal);
}

@vertex
fn vertex(point: Point, @builtin(vertex_index) i: u32, @builtin(instance_index) place: u32) -> Seen {
    let body = bodies[lists[place]];
    let bone = placed(point, body.bones);
    let rest = at_rest(point, i, body);
    let at = rest.at;
    let away = body.away + at * bone;
    var seen: Seen;
    seen.clip = g.clip * vec4f(away, 1.0);
    seen.away = away;
    seen.normal = normalize(vec4f(rest.normal, 0.0) * bone);
    seen.coat = lists[place];
    seen.uv = point.uv;
    seen.model = at.xyz;
    seen.now = g.steady * vec4f(away, 1.0);
    seen.before = g.before * vec4f(body.away_before + at * placed(point, body.bones_before), 1.0);
    seen.own = vec3f(body.young, body.toasted, max(length(bones[body.bones].placed[0].xyz), 1e-3));
    seen.soot = 0.0;
    if body.sooty > 0.0 { seen.soot = sooty(point, body.bones); }
    let first = body.wounds & 0xffffffu;
    seen.wounds = vec2u(first, first + (body.wounds >> 24u));
    return seen;
}

@vertex
fn shadow(point: Point, @builtin(vertex_index) i: u32, @builtin(instance_index) place: u32) -> @builtin(position) vec4f {
    let body = bodies[lists[place]];
    return g.shadow_clip[now.view] * vec4f(body.away + at_rest(point, i, body).at * placed(point, body.bones), 1.0);
}

// Pupils narrow to slits with age. This squeezes the picture of an eye sideways, so that a pupil that
// is `own` wide has the width for this age. Both pictures then show the same pupil, and it stays sharp.
fn squeezed(uv: vec2f, own: f32, age: f32, wider: f32) -> vec2f {
    if now.grown_pupil == 0.0 { return uv; }
    let wide = min(mix(now.grown_pupil, now.young_pupil, age) * wider, 0.2);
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

fn blend(grown: texture_2d<f32>, young: texture_2d<f32>, uv: vec2f, age: f32, wider: f32) -> vec4f {
    let old = textureSampleBias(grown, fine_repeat, squeezed(uv, now.grown_pupil, age, wider), log2(finer()));
    // The next pixel may belong to an animal of another age, so this comes before the question.
    let at = squeezed(uv, now.young_pupil, age, wider);
    let dx = dpdx(at) * finer();
    let dy = dpdy(at) * finer();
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

fn uneven(p: vec3f) -> f32 {
    return 0.5 * (value_noise(p.xz + p.y * 0.71) + value_noise(p.zy + p.x * 0.63 + 7.3));
}

// Claws tear four lines into the skin. They dig in deep where they begin, and get thinner until they leave. `px` and `py`
// are how the place on the model at rest and the one in the world change from pixel to pixel.
fn tear(s: ptr<function, Surface>, wound: Bone, p: vec3f, px: array<vec3f, 2>, py: array<vec3f, 2>) {
    let there = p - wound.placed[0].xyz;
    let along = wound.placed[1].xyz;
    let out = wound.placed[2].xyz;
    let fresh = wound.placed[2].w;
    let gap = wound.placed[1].w;
    let l = dot(there, along) / wound.placed[0].w;
    let deep = dot(there, out);
    if abs(l) > 1.2 || abs(deep) > 0.45 { return; }
    let side = cross(out, along);
    let luck = wound.soot.x;
    // No paw goes in a straight line.
    let bend = (l * l - 0.4) * gap * (luck * 2.0 - 1.0) * 1.6;
    let shakes = (uneven(p * 11.0 + luck * 37.0) - 0.5) * gap * 0.34;
    let w = dot(there, side) + bend + shakes;
    let which = clamp(round(w / gap + 1.5), 0.0, 3.0);
    let off = w - (which - 1.5) * gap;
    let own = fract(vec2f(which * 0.618, which * 0.381) + luck * vec2f(1.0, 3.7));
    // The two in the middle are longer.
    let starts = -1.0 + 0.22 * own.x + 0.10 * abs(which - 1.5);
    let ends = 1.0 - 0.38 * own.y - 0.12 * abs(which - 1.5);
    let t = saturate((l - starts) / (ends - starts));
    // Claws jump from scale to scale.
    let ragged = 0.42 + 0.72 * uneven(p * 34.0 + which * 5.0) + 0.50 * uneven(p * 13.0 + which * 9.0);
    let half = gap * 0.21 * smoothstep(0.0, 0.14, t) * pow(1.0 - t, 0.62) * ragged * smoothstep(0.0, 0.55, fresh);
    if half < 1e-4 { return; }
    // Metres of the model in a pixel.
    let pixel = 0.7 * max(length(px[0]), length(py[0]));
    let soft = max(0.45 * half, pixel);
    let covers = saturate(2.0 * half / pixel);
    let far = abs(off);
    let open = smoothstep(half + 0.5 * soft, max(half - 0.5 * soft, 0.0), far) * covers;
    let rim = smoothstep(2.6 * half + pixel, half, far) * (1.0 - open) * covers;
    // It dries while it closes.
    let dry = 1.0 - smoothstep(0.35, 1.0, fresh);
    let middle = saturate(1.0 - far / half);
    // Raw at the edges, and dark in the depth.
    let raw = mix(vec3f(0.118, 0.018, 0.013), vec3f(0.050, 0.022, 0.015), dry);
    let flesh = mix(raw, raw * vec3f(0.26, 0.20, 0.22), smoothstep(0.15, 0.85, middle)) * (0.55 + 0.6 * uneven(p * 61.0));
    // Torn scales stand up beside it, and the skin around is a little darker.
    let around = smoothstep(4.5 * half + pixel, half, far) * covers;
    (*s).albedo *= mix(vec3f(1.0), vec3f(0.78, 0.60, 0.52), around * mix(0.8, 0.35, dry));
    let chips = rim * smoothstep(0.46, 0.66, uneven(p * 47.0 + 3.0));
    (*s).albedo = mix((*s).albedo, (*s).albedo * 0.6 + vec3f(0.110, 0.092, 0.062), chips * 0.6);
    (*s).albedo = mix((*s).albedo, flesh, open);
    (*s).roughness = mix((*s).roughness, mix(0.34, 0.78, dry), open);
    (*s).occlusion *= 1.0 - 0.35 * open * middle;
    // Its walls go down from both sides.
    let n = (*s).normal;
    let aside = cross(py[1], n) * dot(px[0], side) + cross(n, px[1]) * dot(py[0], side);
    let size = length(aside) * sign(dot(cross(px[1], py[1]), n) + 1e-30);
    if abs(size) > 1e-20 {
        let steep = sign(off) * (0.95 * open * (1.0 - middle * middle) - 0.45 * chips);
        (*s).normal = normalize(n - aside / size * steep);
    }
}

/// Noise on the skin, seen from the three sides of the model. `side` says how much of each.
fn laid_on(p: vec3f, side: vec3f, metres: f32, foot: f32) -> vec4f {
    var sum = vec4f(0.0);
    if side.x > 0.02 { sum += (noises(p.zy, metres, foot) - 0.5) * side.x; }
    if side.y > 0.02 { sum += (noises(p.xz + 0.31 * metres, metres, foot) - 0.5) * side.y; }
    if side.z > 0.02 { sum += (noises(p.xy + 0.57 * metres, metres, foot) - 0.5) * side.z; }
    return sum;
}

/// Metres that the finest grain stands out, which the pictures have no room for: pores and scratches on scales and horns,
/// and small creases in the skin of wings.
fn relief(p: vec3f, side: vec3f, foot: f32) -> f32 {
    if now.kind == 2u {
        let folds = laid_on(p, side, 0.55, foot);
        let fine = laid_on(p, side, 0.13, foot);
        return 0.0011 * (sqrt(abs(folds.z) + 0.02) + 0.8 * sqrt(abs(folds.w) + 0.02)) + 0.0006 * fine.w;
    }
    // Horns grow lengthwise, but their ways differ, so they only get the grain.
    let pores = laid_on(p, side, 0.16, foot);
    let dents = laid_on(p, side, 0.47, foot);
    return 0.0016 * pores.w + 0.0020 * pores.z + 0.0036 * dents.w;
}

@fragment
fn fragment(seen: Seen, @builtin(front_facing) front: bool) -> Written {
    let young = seen.own.x;
    let surface = blend(surfaces, young_surfaces, seen.uv, young, 1.0);
    var n = normalize(seen.normal);
    // Wings are thin: from below their upper side is seen from inside.
    if !front { n = -n; }
    // The ways of u and v on the surface, from the picture itself.
    let px = dpdx(seen.away);
    let py = dpdy(seen.away);
    let along = array<vec3f, 2>(dpdx(seen.model), px);
    let across = array<vec3f, 2>(dpdy(seen.model), py);
    let dx = dpdx(seen.uv);
    let dy = dpdy(seen.uv);
    let a = cross(py, n);
    let b = cross(n, px);
    let t = a * dx.x + b * dy.x;
    let u = a * dx.y + b * dy.y;
    let size = max(dot(t, t), dot(u, u));
    let turns = sign(dot(cross(px, py), n) + 1e-30);
    let eye = now.kind == 4u || now.grown_pupil > 0.0;
    var uv = seen.uv;
    if eye && size > 1e-20 {
        // The iris lies deeper than the clear skin in front of it, so it shifts when one looks from the side.
        let way = normalize(seen.away);
        let inside = smoothstep(0.34, 0.20, length(uv - 0.5));
        uv += vec2f(dot(way, t), dot(way, u)) * inverseSqrt(size) * turns * 0.055 * inside;
    }
    if size > 1e-20 && !eye {
        let bumps = blend(normals, young_normals, seen.uv, young, 1.0).xy * 2.0 - 1.0;
        let bent = n + (t * bumps.x - u * bumps.y) * inverseSqrt(size) * turns;
        n = normalize(bent);
    }
    var s: Surface;
    var gloss = 0.0;
    var rougher = 0.0;
    if now.kind == 0u {
        s.albedo = blend(colors, young_colors, uv, young, 1.0).rgb;
    } else {
        let wider = select(1.0, coats[seen.coat].numbers[7].w, now.kind == 4u);
        let detail = blend(colors, young_colors, uv, young, wider);
        let there = textureSampleBias(places, fine_repeat, squeezed(uv, now.grown_pupil, young, wider), log2(finer()));
        let own_fields = textureSampleBias(fields, fine_repeat, seen.uv, log2(finer()));
        let own_cells = textureSampleBias(cells, fine_repeat, seen.uv, log2(finer()));
        gloss = coats[seen.coat].numbers[6].w;
        var color: vec3f;
        switch now.kind {
            case 1u: { color = skin_color(seen.coat, detail, there, own_fields, own_cells); }
            case 2u: { color = wing_color(seen.coat, detail, there, own_fields); }
            case 3u: { color = hard_color(seen.coat, detail, there); }
            default: { color = eye_color(seen.coat, detail, there); gloss = 0.0; }
        }
        if now.kind == 1u {
            // No two scales are worn alike.
            rougher = (own_cells.y - 0.5) * 0.22;
            // Scales that shimmer show their other colour where one looks along them.
            let slant = 1.0 - abs(dot(n, normalize(seen.away)));
            let sheen = coats[seen.coat].numbers[8].yzw;
            color = mix(color, sheen * (0.35 + 0.65 * own_cells.y), coats[seen.coat].numbers[7].y * smoothstep(0.15, 0.95, slant) * 0.7);
        }
        s.albedo = from_srgb(saturate(color));
    }
    // Not from `model`, because folded skin is pressed together, and each triangle in another way.
    let foot = max(length(px), length(py)) / seen.own.z;
    if now.kind != 0u && !eye && foot < 0.008 {
        let faces = abs(cross(along[0], across[0]));
        let side = faces * faces / max(dot(faces, faces), 1e-20);
        let close = 1.0 - smoothstep(0.003, 0.008, foot);
        let step = max(foot, max(length(along[0]), length(across[0])));
        let here = relief(seen.model, side, step);
        let rises = (vec2f(relief(seen.model + along[0], side, step), relief(seen.model + across[0], side, step)) - here) * min(1.5 * foot / step, 1.0);
        let steep = (a * rises.x + b * rises.y) * turns / max(abs(dot(cross(px, py), n)), 1e-12);
        n = normalize(n - steep * close * min(1.0, 0.8 / max(length(steep), 1e-6)));
        let worn = laid_on(seen.model, side, 0.9, foot);
        let wing = now.kind == 2u;
        rougher += ((worn.z * 0.5 + worn.w * 0.3) * select(1.0, 0.35, wing) + select(0.0, 0.07, wing)) * close;
        s.albedo *= 1.0 + (worn.y * 0.25 + worn.w * 0.20) * close;
    }
    s.normal = n;
    s.roughness = clamp(surface.g - 0.20 * gloss + rougher, 0.12, 0.97);
    if eye {
        // Wet all over, and the light that gets in gathers on the far side of the iris.
        s.roughness = 0.10;
        if size > 1e-20 {
            let light = vec2f(dot(g.to_light, t), dot(g.to_light, u)) * inverseSqrt(size) * turns;
            let at = (uv - 0.5) / 0.27;
            s.albedo *= 0.72 * (1.0 + 0.9 * clamp(dot(light, -at), -0.5, 0.8) * step(dot(at, at), 2.0));
        }
    } else {
        // Far away, a pixel shows many scales that face different ways, and together they are less shiny.
        let bends = min(dot(dpdx(n), dpdx(n)) + dot(dpdy(n), dpdy(n)), 0.5);
        s.roughness = sqrt(sqrt(square(square(s.roughness)) + bends * 0.12));
    }
    s.occlusion = surface.r;
    // 1 stands for the skin of wings, and leaves have less.
    s.transmission = step(0.35, surface.b);
    if seen.own.y > 0.0 { toast(&s, seen.model, seen.own.y); }
    for (var i = seen.wounds.x; i < seen.wounds.y; i++) { tear(&s, bones[i], seen.model, along, across); }
    if seen.soot > 0.004 { blacken(&s, seen.model, seen.soot); }
    return write(s, moved(seen.now, seen.before));
}
