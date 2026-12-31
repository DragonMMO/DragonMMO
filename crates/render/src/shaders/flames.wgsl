//use burnt
//use heat
//use air
//use boxes
//use jets
// Flames on land and in trees that burn, the smoke above, and breath, at half the size of the picture. Each
// box holds the flames of 4 m of land or of one tree, a column of smoke, or a piece of a jet, so only what
// burns costs anything.

@group(1) @binding(0) var<storage, read> boxes: array<Box>;
@group(1) @binding(1) var flame_map: texture_2d<f32>;
@group(1) @binding(2) var noise: texture_3d<f32>;
@group(1) @binding(3) var depth_map: texture_depth_2d;
@group(1) @binding(4) var air: texture_3d<f32>;
@group(1) @binding(5) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(6) var<storage, read> exposure: vec4f;
@group(1) @binding(7) var<storage, read> jets: array<End>;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) which: u32,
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
    return Seen(g.clip * vec4f(from_eye(mix(box.low, box.high, p)), 1.0), which);
}

struct Flame {
    // Of a flame, or how brightly smoke is lit.
    heat: f32,
    // How much light it stops per metre.
    thick: f32,
}

const RISES: f32 = 3.4;

/// Two sizes of curls that rise, and faster the smaller they are.
fn curls(p: vec3f) -> vec2f {
    let slow = textureSampleLevel(noise, smooth_repeat, vec3f(p.x, p.y * 0.55 - g.time * RISES * 0.45, p.z) / 5.7, 0.0);
    let q = p + (slow.yzw - 0.5) * vec3f(1.3, 0.5, 1.3);
    let fast = textureSampleLevel(noise, smooth_repeat, vec3f(q.z, q.y * 0.42 - g.time * RISES * 0.62, q.x) / 2.3 + 0.37, 0.0);
    return vec2f(slow.x, fast.x) - 0.5;
}

/// Flames are thin sheets of light around gas that one can look through.
fn sheets(body: f32, n: vec2f) -> f32 {
    let edge = smoothstep(0.0, 0.16, body);
    return edge * (0.35 + 0.95 * smoothstep(0.22, 0.02, abs(n.x + n.y * 0.6)));
}

fn on_land(box: Box, p: vec3f) -> Flame {
    let here = textureSampleLevel(flame_map, smooth_clamp, on_map(box.page, box.a.xy, p.xz), 0.0);
    let above = p.y - box.a.w - here.x;
    if here.y < 0.02 || above > here.y * 1.7 || above < -0.3 { return Flame(0.0, 0.0); }
    let up = max(above, 0.0) / here.y;
    let n = curls(p);
    // Whole at the ground, and torn into tongues above.
    let body = 0.62 - 0.90 * up + n.x * 1.6 * (0.45 + min(up, 0.9)) + n.y * 1.9 * (0.35 + min(up, 0.9)) - square(smoothstep(0.7, 1.7, up)) * 1.6;
    return Flame(0.60 + 0.34 * body + 0.10 * here.z - 0.08 * up, sheets(body, n) * smoothstep(0.0, 0.35, here.y) * 2.6);
}

fn in_tree(box: Box, p: vec3f) -> Flame {
    // Curls move it by less than 2 m. Where even that doesn't burn, there is no need to look at them.
    let about = fire_far(p - vec3f(0.0, 0.9, 0.0) - box.b.xyz);
    let since = box.b.w - about / PACE;
    if about - 2.0 > box.c.x || about + 2.0 < box.c.y || since + 2.0 / PACE < -0.1 || since - 2.0 / PACE > 2.8 { return Flame(0.0, 0.0); }
    let n = curls(p);
    // Leaves burn below and beside where one sees their flames.
    let source = p - vec3f(n.y * 1.2, 0.9 + n.x * 2.4, n.x * 1.2);
    let far = fire_far(source - box.b.xyz);
    if far > box.c.x || far < box.c.y { return Flame(0.0, 0.0); }
    let age = box.b.w - far / PACE;
    let burns = smoothstep(-0.1, 0.5, age) * (1.0 - smoothstep(1.0, 2.8, age));
    if burns <= 0.0 { return Flame(0.0, 0.0); }
    let rise = source - box.a.xyz;
    let up = rise.y / box.a.w;
    let off = length(rise.xz - box.d.xy * rise.y) / (box.c.z * mix(1.0, 1.45 * (1.05 - up), box.c.w));
    let out = length(vec2f(off, (up - 0.67) / 0.46));
    let body = burns * 1.05 - 0.50 + n.x * 1.5 + n.y * 1.5 - smoothstep(0.72, 1.12, out) * 1.5;
    return Flame(0.60 + 0.30 * body + 0.06 * burns, sheets(body, n) * 1.25);
}

const SMOKE_RISES: f32 = 3.2;

/// Smoke rises, drifts with the wind and gets wider. Its curls are far larger than those of flames.
fn in_smoke(box: Box, p: vec3f) -> Flame {
    let up = p.y - box.a.y;
    let h = up / box.a.w;
    let off = p.xz - box.a.xz - g.wind * up / SMOKE_RISES * 0.6;
    // Embers smoke in thin wisps.
    let foot = box.b.y * mix(1.0, 0.55, box.b.w);
    let wide = foot + up * mix(0.27, 0.20, box.b.w);
    let out = length(off) / wide;
    if out > 1.3 { return Flame(0.0, 0.0); }
    let q = p - vec3f(g.wind.x * 0.6, SMOKE_RISES, g.wind.y * 0.6) * g.time;
    let a = textureSampleLevel(noise, smooth_repeat, q / 23.0, 0.0);
    // The rest can't make smoke of this.
    let most = 0.62 - out * out * 0.75 + (a.x - 0.5) * 2.6 - h * 0.30 + 0.85;
    if most <= 0.10 || h <= out * out * 0.10 { return Flame(0.0, 0.0); }
    let b = textureSampleLevel(noise, smooth_repeat, (q.zyx + (a.yzw - 0.5) * 5.0) / 8.3, 0.0);
    let body = 0.62 - out * out * 0.75 + (a.x - 0.5) * 2.6 + (b.x - 0.5) * 1.7 - h * 0.30;
    // It starts lower in the middle and in torn shreds, so that it has no flat underside.
    let start = h - out * out * 0.10 - max(b.y - 0.42, 0.0) * 0.7;
    let much = smoothstep(0.10, 0.62, body) * smoothstep(0.0, 0.22, start) * square(1.0 - h) * smoothstep(1.3, 0.8, out);
    if much <= 0.0 { return Flame(0.0, 0.0); }
    // Where it gets thicker towards the light, it stands in its own shadow.
    let c = textureSampleLevel(noise, smooth_repeat, (q + g.to_light * 2.2) / 23.0, 0.0);
    let lit = clamp(0.62 + (a.x - c.x) * 4.5 - dot(off, g.to_light.xz) / wide * -0.25, 0.22, 1.15);
    return Flame(lit, much * box.b.x * foot / wide * mix(0.75, 0.30, box.b.w));
}

/// How far flames reach out of a jet, next to how wide it is.
const REACH: f32 = 1.5;
/// Metres after which the noise of a jet repeats, see `jets.rs`.
const REPEATS: f32 = 26.0;

/// Metres per second that eddies are faster or slower than the jet, each size the other way, so that the fire churns.
const CHURNS: f32 = 3.0;
/// Metres that a pixel of the flames shows where the ray meets the box.
var<private> pixel_shows: f32;
/// How deep the last place in a jet was below its surface, next to how wide it is.
var<private> deep: f32;

/// Where eddies are looked for in a jet.
struct Eddy {
    // Metres along the jet of an adult, and next to how wide it is.
    flown: f32,
    across: vec2f,
    // How wide it is there, for an adult, and the time as fast as the dragon lives.
    wide: f32,
    time: f32,
}

/// One size of eddies in a jet: `size` 0 is the largest, and each next one is half as large. `fine` says how many sizes
/// it is from the ones that are as large as the jet is wide. All that depends on it has to be smooth, because each size
/// starts as the finest one and ends as the largest. `larger` are the eddies that carry it along.
fn eddies(size: f32, fine: f32, at: Eddy, larger: vec4f) -> vec4f {
    let often = exp2(size) / REPEATS;
    let ahead = fract(at.time * CHURNS * often) * (fract(size * 0.5) * 4.0 - 1.0);
    let carried = saturate(fine) * exp2(-fine);
    let across = (at.across + larger.yz * 0.28 * carried) * exp2(0.65 * fine);
    let flown = at.flown + larger.w * at.wide * 1.6 * carried;
    return textureSampleLevel(noise, smooth_repeat, vec3f(flown * often - ahead, across + size * 0.37), 0.0) - 0.5;
}

/// A piece of a jet. It rolls out into billows that grow with it: bright inside, orange outside, and dark in the
/// creases and where it gets old.
fn in_jet(a: End, b: End, p: vec3f) -> Flame {
    let past = dot(p - a.at, a.along);
    let t = saturate(past / max(past + dot(b.at - p, b.along), 1e-3));
    let wide = mix(a.wide, b.wide, t);
    let age = mix(a.age, b.age, t);
    let old = smoothstep(0.05, 0.40, age);
    let off = p - mix(a.at, b.at, t);
    let out = length(off) / wide;
    deep = -1.0;
    if out > REACH { return Flame(0.0, 0.0); }
    let along = mix(a.along, b.along, t);
    let side = mix(a.side, b.side, t);
    let across = vec2f(dot(off, side), dot(off, cross(along, side))) / (wide * 3.6);
    // In metres of an adult. The outside is slower than the middle and hangs back.
    let own = wide / abs(a.size);
    let flown = mix(a.flown, b.flown, t) + out * out * own * 0.3;
    let at = Eddy(flown, across, own, g.time / sqrt(abs(a.size)));
    // Eddies are as large as the jet is wide, and stretched where it is fast. So larger ones take over on the way.
    let level = clamp(log2(REPEATS / (own * 3.6 * mix(5.0, 1.25, smoothstep(0.0, 0.35, age)))), 0.0, 6.0);
    let first = floor(level);
    let next = level - first;
    let big = eddies(first, -next, at, vec4f(0.0));
    let middle = eddies(first + 1.0, 1.0 - next, at, big);
    // Nobody sees small ones from far away.
    var small = vec4f(0.0);
    var tiny = vec4f(0.0);
    if pixel_shows < wide * 0.25 { small = eddies(first + 2.0, 2.0 - next, at, middle); }
    if pixel_shows < wide * 0.12 { tiny = eddies(first + 3.0, 3.0 - next, at, small); }
    let shares = vec4f(1.0 - next, mix(0.55, 1.0, next), mix(0.30, 0.55, next), 0.30 * next);
    let lumps = dot(vec4f(big.x, middle.x, small.x, tiny.x), shares);
    let fine = (middle * (1.0 - next) + small + tiny * next) * 0.6;
    // Round hills with sharp creases between them.
    let hills = dot(abs(vec4f(big.y, middle.y, small.y, tiny.y)), shares) * 2.0 - 0.36;
    let rolls = mix(0.35, 1.0, smoothstep(0.0, 0.22, age));
    // Old gas hangs behind the jet.
    let late = dot(off, a.behind) / wide * old * 0.5;
    var body = 0.86 - out + (lumps * 1.7 + hills * 0.8) * rolls + late;
    // It burns up from the outside, and in shreds.
    body -= smoothstep(0.55, 1.0, age) * (1.1 + lumps);
    // The largest billows end before REACH, or it would cut them off round.
    body -= smoothstep(0.85, REACH, out) * (1.0 + max(body, 0.0));
    deep = body;
    // Where it ends, it is torn.
    var there = smoothstep(lumps + 0.3, lumps + 0.5, mix(a.much, b.much, t));
    // In the throat it begins softly, and round.
    if a.age <= 0.0 { there *= smoothstep(0.0, 0.7 * a.size, past - out * out * a.wide); }
    let flame = smoothstep(0.0, 0.20, body);
    let soot = smoothstep(-0.50, 0.10, body + late * 0.8) * old * 0.20;
    // Fresh fire comes along the middle, and it is hottest where it leaves the mouth.
    let fresh = 1.0 - smoothstep(0.0, 0.30, age);
    let core = smoothstep(0.85, 0.0, out - lumps * 0.8) * (1.0 - 0.75 * smoothstep(0.05, 0.75, age));
    // Thin dark folds where eddies meet.
    let folds = smoothstep(0.075, 0.0, abs(fine.x)) * (1.0 - core * 0.7);
    let heat = 0.56 + 0.14 * fresh + 0.25 * smoothstep(0.0, 0.9, body) + 0.23 * core + hills * 0.42 * mix(0.5, 1.0, old) + fine.w * 0.26
        - 0.085 * folds - 0.10 * age;
    return Flame(mix(0.40, heat, flame), max(flame, soot) * there * min(2.2 * abs(a.size) / wide, 10.0) * 2.0);
}

/// How far smoke of a breath reaches, next to its radius, and metres per second that its curls rise.
const PUFF: f32 = 1.2;
const PUFF_RISES: f32 = 1.9;

/// A puff of black smoke where fire has burned out in the air. All puffs share their curls, so they are one cloud.
fn in_soot(box: Box, p: vec3f) -> Flame {
    let off = p - box.a.xyz;
    let out = length(off) / box.a.w;
    let large = box.b.w;
    let most = 0.80 - out * out * 0.95 - box.b.z * 0.50;
    if out > PUFF { return Flame(0.0, 0.0); }
    let q = p - vec3f(g.wind.x * 0.6, PUFF_RISES * sqrt(large), g.wind.y * 0.6) * g.time;
    let a = textureSampleLevel(noise, smooth_repeat, q / (17.0 * large), 0.0);
    let rough = most + (a.x - 0.5) * 2.4;
    // Small curls can't fill this.
    if rough < -0.55 { return Flame(0.0, 0.0); }
    let b = textureSampleLevel(noise, smooth_repeat, (q.zyx + (a.yzw - 0.5) * 4.0 * large) / (6.1 * large), 0.0);
    let body = rough + (b.x - 0.5) * 1.8;
    let much = smoothstep(0.05, 0.60, body) * smoothstep(PUFF, 0.75, out);
    if much <= 0.0 { return Flame(0.0, 0.0); }
    // Where it gets thicker towards the light, it stands in its own shadow.
    let c = textureSampleLevel(noise, smooth_repeat, (q + g.to_light * 1.7 * large) / (17.0 * large), 0.0);
    let lit = clamp(0.55 + (a.x - c.x) * 4.5 + dot(off, g.to_light) / box.a.w * 0.30, 0.15, 1.2);
    return Flame(lit, much * box.b.x * 3.6 / box.a.w);
}

struct Drawn {
    // Light, and how much it covers.
    @location(0) light: vec4f,
    // How it moved on the screen and how far away it is, both times how much it covers, and that.
    @location(1) motion: vec4f,
}

const STEPS: i32 = 72;

@fragment
fn fragment(seen: Seen) -> Drawn {
    let box = boxes[seen.which];
    let pixel = min(vec2u(seen.clip.xy) * 2u + drawn_corner(), vec2u(g.size) - 1u);
    let uv = (vec2f(pixel) + 0.5) / g.size;
    let depth = textureLoad(depth_map, pixel, 0);
    let behind = away(uv, max(depth, 1e-7));
    let way = normalize(behind);
    let a = from_eye(box.low) / way;
    let b = from_eye(box.high) / way;
    let low = min(a, b);
    let high = max(a, b);
    var begin = max(max(low.x, max(low.y, low.z)), 0.15);
    var end = min(min(high.x, min(high.y, high.z)), select(length(behind), 1e6, depth == 0.0));
    if end <= begin { discard; }
    let tree = box.page == TREE;
    let smoke = box.page == SMOKE;
    let jet = box.page == JET;
    let soot = box.page == SOOT;
    var step = max(select(0.12, 0.28, tree), begin * 0.009);
    if smoke { step = max(1.0, begin * 0.025); }
    if soot {
        // Only the ball in the box.
        let o = g.eye - box.a.xyz;
        let half = dot(o, way);
        let under = half * half - dot(o, o) + square(box.a.w * PUFF);
        if under <= 0.0 { discard; }
        begin = max(begin, -half - sqrt(under));
        end = min(end, -half + sqrt(under));
        if end <= begin { discard; }
        step = max(box.a.w * 0.30, begin * 0.035);
    }
    var one: End;
    var two: End;
    if jet {
        one = jets[u32(box.a.x)];
        two = jets[u32(box.a.x) + 1u];
        let wide = max(one.wide, two.wide);
        // Only what lies between both planes and near the middle.
        let most = select(0.0, wide * REACH, two.size < 0.0);
        let ends = vec2f(dot(g.eye - one.at, one.along), dot(two.at - g.eye, two.along) + most);
        let paces = vec2f(dot(way, one.along), -dot(way, two.along));
        for (var i = 0; i < 2; i++) {
            let to = -ends[i] / select(paces[i], 1e-6, abs(paces[i]) < 1e-6);
            if paces[i] > 0.0 { begin = max(begin, to); } else { end = min(end, to); }
        }
        let along = normalize(two.at - one.at + one.along * 1e-3);
        let o = cross(g.eye - one.at, along);
        let d = cross(way, along);
        let across = dot(d, d);
        let half = dot(o, d);
        let under = half * half - across * (dot(o, o) - square(wide * REACH));
        if under <= 0.0 { discard; }
        begin = max(begin, (-half - sqrt(under)) / max(across, 1e-6));
        end = min(end, (-half + sqrt(under)) / max(across, 1e-6));
        if end <= begin { discard; }
        pixel_shows = begin * 2.0 / g.focal;
        step = max(wide * 0.10, begin * 0.004);
    }
    // Whole steps between both ends, or the place of the last one would show as a pattern.
    step = (end - begin) / clamp(ceil((end - begin) / step), 1.0, select(f32(STEPS), 40.0, smoke));
    // Light on smoke: of the sky, the sun, and the fire below.
    let day = (ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.8 + g.light * 0.10) * mix(vec3f(0.27, 0.255, 0.245), vec3f(0.62, 0.62, 0.63), box.b.w)
        // Only fire is too bright for eyes in the dark.
        / dazzled(exposure.x);
    let below = vec3f(1.0, 0.34, 0.09) * box.b.z;
    // Smoke of a breath is black, and at first the fire still shines in it.
    let on_puff = (ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.055 + g.light * 0.0065) / dazzled(exposure.x);
    let in_puff = vec3f(1.0, 0.30, 0.07) * box.b.y * 1.2;
    // Soot in a jet takes a little of it, too.
    let on_soot = (ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.055 + g.light * 0.003) * f32(jet) / dazzled(exposure.x);
    var t = begin + step * grain(floor(seen.clip.xy));
    var light = vec3f(0.0);
    var left = 1.0;
    var mean = 0.0;
    for (var i = 0; i < STEPS && t < end && left > 0.02; i++) {
        let p = g.eye + way * t;
        var flame: Flame;
        var stride = step;
        if tree { flame = in_tree(box, p); } else if smoke { flame = in_smoke(box, p); } else if soot { flame = in_soot(box, p); } else if jet {
            flame = in_jet(one, two, p);
            // Its surface needs the closest look.
            stride *= mix(0.45, 1.7, smoothstep(0.05, 0.60, abs(deep - 0.08)));
        } else { flame = on_land(box, p); }
        if flame.thick > 0.001 {
            let gone = 1.0 - exp(-flame.thick * stride);
            if smoke { light += left * gone * (day * flame.heat + below * exp(-(p.y - box.a.y) * 0.22)); } else if soot { light += left * gone * (on_puff * flame.heat + in_puff); } else { light += left * gone * (hot(flame.heat) + on_soot); }
            let hides = gone * select(0.45, 1.0, smoke || jet || soot);
            mean += left * hides * t;
            left *= 1.0 - hides;
        }
        t += stride;
    }
    let covers = 1.0 - left;
    if covers < 0.002 { discard; }
    let now = way * mean / covers;
    var pace = select(vec3f(0.0, RISES, 0.0), vec3f(g.wind.x * 0.6, SMOKE_RISES, g.wind.y * 0.6), smoke);
    if jet { pace = (one.velocity + two.velocity) * 0.5; }
    if soot { pace = box.c.xyz; }
    let rose = pace * (g.time - g.last_time);
    let motion = moved(g.steady * vec4f(now, 1.0), g.before * vec4f(now - rose, 1.0));
    // What stands behind thin smoke would blur if it moved with it.
    let moves = select(select(1.0, smoothstep(0.25, 0.85, covers), jet || soot), 0.12, smoke);
    return Drawn(vec4f(light, covers), vec4f(motion * covers, mean, covers) * moves);
}
