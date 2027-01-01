//use burnt
//use heat
//use volumes
// Flames on land and in trees that burn, the smoke above, and breath. Each box holds the flames of 4 m of land or of
// one tree, a column of smoke, or a piece of a jet, so only what burns costs anything.

const RISES: f32 = 3.4;

/// Metres that a pixel of the flames shows where the ray meets the box.
var<private> pixel_shows: f32;
/// Metres that one look into a box stands for. Finer parts of the noise would only be grain, and take longer.
var<private> sees: f32;

/// The noise, if all of it is so many metres wide.
fn rough(at: vec3f, metres: f32) -> vec4f {
    return textureSampleLevel(noise, smooth_repeat, at, clamp(log2(sees * 128.0 / metres), 0.0, 3.0));
}

/// Three sizes of curls that rise, and faster the smaller they are. Flames are drawn out on their way up.
fn curls(p: vec3f) -> vec3f {
    let slow = rough(vec3f(p.x, p.y * 0.42 - g.time * RISES * 0.38, p.z) / 5.7, 5.7);
    let q = p + (slow.xzw - 0.5) * vec3f(1.5, 0.5, 1.5);
    let fast = rough(vec3f(q.z, q.y * 0.26 - g.time * RISES * 0.45, q.x) / 1.9 + 0.37, 1.9);
    // Nobody sees small ones from far away.
    var fine = 0.5;
    if pixel_shows < 0.03 {
        let r = q + (fast.xzw - 0.5) * vec3f(0.55, 0.2, 0.55);
        fine = rough(vec3f(r.x, r.y * 0.20 - g.time * RISES * 0.45, r.z) / 0.71 + 0.71, 0.71).x;
        fine = mix(fine, 0.5, smoothstep(0.015, 0.03, pixel_shows));
    }
    return vec3f(slow.x, fast.x, fine) - 0.5;
}

/// Flames are thin sheets of light around gas that one can look through.
fn sheets(body: f32, n: vec3f) -> f32 {
    let edge = smoothstep(0.0, 0.13, body);
    return edge * (0.16 + 1.15 * smoothstep(0.17, 0.01, abs(n.x + n.y * 0.6 + n.z * 0.35)));
}

/// Gas that has cooled down doesn't glow any more, and one sees through it.
fn clear(heat: f32) -> f32 { return smoothstep(0.34, 0.62, heat); }

fn on_land(box: Box, p: vec3f) -> Flame {
    let here = textureSampleLevel(flame_map, smooth_clamp, on_map(box.page, box.a.xy, p.xz), 0.0);
    let above = p.y - box.a.w - here.x;
    if here.y < 0.02 || above > here.y * 1.7 || above < -0.3 { return Flame(0.0, 0.0); }
    let up = max(above, 0.0) / here.y;
    let n = curls(p);
    // Whole at the ground, and torn into tongues above.
    let torn = 0.35 + min(up, 0.9);
    let body = 0.60 - 0.90 * up + n.x * 1.7 * (torn + 0.1) + (n.y * 1.9 + n.z * 0.9) * torn - square(smoothstep(0.7, 1.7, up)) * 1.6;
    // Hottest low in the middle of a tongue. The tips are red, and go out.
    let heat = 0.60 + 0.34 * body + 0.10 * here.z - 0.19 * up + n.y * 0.32 + n.z * 0.36;
    return Flame(heat, sheets(body, n) * smoothstep(0.0, 0.35, here.y) * 3.0 * clear(heat));
}

/// How far something is from the middle of a crown, if that ends at 1. Nobody has to know what is less than `near` metres off.
fn in_crown(box: Box, at: vec3f, near: f32) -> f32 {
    let rise = at - box.a.xyz;
    let up = rise.y / box.a.w;
    let wide = box.c.z * mix(1.0, 1.45 * (1.05 - up), box.c.w);
    let off = max(length(rise.xz - box.d.xy * rise.y) - near, 0.0) / max(wide, 0.01);
    return length(vec2f(off, max(abs(up - 0.67) - near / box.a.w, 0.0) / 0.46));
}

/// Whether a place burns now that is so many metres from where the tree caught fire, or one that is less than `near` from it.
fn burns_at(box: Box, far: f32, near: f32) -> bool {
    let age = box.b.w - far / PACE;
    return far - near <= box.c.x && far + near >= box.c.y && age + near / PACE > -0.1 && age - near / PACE < 2.8;
}

fn in_tree(box: Box, real: vec3f) -> Flame {
    // Curls and billows move it by less than this. Where even that doesn't burn, there is no need to look at them.
    let large = smoothstep(1.5, 5.0, box.c.z);
    let below = vec3f(0.0, 0.9, 0.0);
    var most = 1.6 + 0.30 * large * box.c.z;
    if !burns_at(box, fire_far(real - below - box.b.xyz), most) || in_crown(box, real - below, most) > 1.12 { return Flame(0.0, 0.0); }
    // Large crowns burn in billows with dark gaps between them, and those bulge out at the sides.
    var billow = vec4f(0.0);
    var p = real;
    if large > 0.0 {
        billow = (rough(vec3f(real.x, real.y * 0.55 - g.time * RISES * 0.42, real.z) / 11.0 + 0.19, 11.0) - 0.5) * large;
        p -= vec3f(billow.z, 0.0, billow.w) * 0.9 * box.c.z;
        if billow.x * 2.4 < -1.3 || !burns_at(box, fire_far(p - below - box.b.xyz), 1.6) || in_crown(box, p - below, 1.6) > 1.12 { return Flame(0.0, 0.0); }
    }
    let n = curls(p);
    // Leaves burn below and beside where one sees their flames.
    let source = p - below - vec3f(n.y * 1.2, n.x * 2.4, n.x * 1.2);
    let far = fire_far(source - box.b.xyz);
    if far > box.c.x || far < box.c.y { return Flame(0.0, 0.0); }
    let age = box.b.w - far / PACE;
    let burns = smoothstep(-0.1, 0.5, age) * (1.0 - smoothstep(1.0, 2.8, age));
    if burns <= 0.0 { return Flame(0.0, 0.0); }
    let out = in_crown(box, source, 0.0);
    let body = burns * 1.05 - 0.50 + n.x * 1.5 + n.y * 1.5 + n.z * 0.8 + billow.x * 2.4 - smoothstep(mix(0.72, 0.58, large), 1.12, out) * 1.5;
    let heat = 0.60 + 0.30 * body + 0.06 * burns + n.y * 0.30 + n.z * 0.34 - (0.10 * smoothstep(0.3, 1.0, out) + 0.04) * large;
    // One sees as deep into a large crown as into a small one.
    return Flame(heat, sheets(body, n) * mix(1.5, 1.0, large) * clear(heat));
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
    let a = rough(q / 23.0, 23.0);
    // The rest can't make smoke of this.
    let most = 0.62 - out * out * 0.75 + (a.x - 0.5) * 2.6 - h * 0.30 + 0.85;
    if most <= 0.10 || h <= out * out * 0.10 { return Flame(0.0, 0.0); }
    let b = rough((q.zyx + (a.xzw - 0.5) * 5.0) / 8.3, 8.3);
    let body = 0.62 - out * out * 0.75 + (a.x - 0.5) * 2.6 + (b.x - 0.5) * 1.7 - h * 0.30;
    // It starts lower in the middle and in torn shreds, so that it has no flat underside.
    let start = h - out * out * 0.10 - max(b.z - 0.42, 0.0) * 0.7;
    let much = smoothstep(0.10, 0.62, body) * smoothstep(0.0, 0.22, start) * square(1.0 - h) * smoothstep(1.3, 0.8, out);
    if much <= 0.0 { return Flame(0.0, 0.0); }
    // Where it gets thicker towards the light, it stands in its own shadow.
    let c = rough((q + g.to_light * 2.2) / 23.0, 23.0);
    let lit = clamp(0.62 + (a.x - c.x) * 4.5 - dot(off, g.to_light.xz) / wide * -0.25, 0.22, 1.15);
    return Flame(lit, much * box.b.x * foot / wide * mix(0.75, 0.30, box.b.w));
}

/// How far flames reach out of a jet, next to how wide it is.
const REACH: f32 = 1.5;
/// Metres after which the noise of a jet repeats, see `jets.rs`.
const REPEATS: f32 = 26.0;

/// Metres per second that eddies are faster or slower than the jet, each size the other way, so that the fire churns.
const CHURNS: f32 = 3.0;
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
    // Metres of the largest eddies from side to side.
    metres: f32,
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
    return rough(vec3f(flown * often - ahead, across + size * 0.37), at.metres / exp2(0.65 * fine)) - 0.5;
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
    let at = Eddy(flown, across, own, g.time / sqrt(abs(a.size)), wide * 3.6);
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
    body -= smoothstep(0.50, 1.0, age) * (1.1 + lumps * 2.2);
    // The largest billows end before REACH, or it would cut them off round.
    body -= smoothstep(0.85, REACH, out) * (1.0 + max(body, 0.0));
    deep = body;
    // Where it ends, it is torn. Where it ends within one piece, because it lands on something, a cut would show, so there
    // it gets thin and round.
    let lands = smoothstep(0.55, 0.95, abs(a.much - b.much));
    let much = mix(a.much, b.much, t) - out * out * 0.70 * lands;
    let torn = lumps * mix(1.0, 2.2, lands);
    var there = smoothstep(torn + mix(0.3, 0.10, lands), torn + mix(0.5, 0.45, lands), much) * mix(1.0, smoothstep(0.0, 0.35, much), lands);
    // In the throat it begins softly, and round.
    if a.age <= 0.0 { there *= smoothstep(0.0, 1.3 * a.size, past - out * out * a.wide); }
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
    let a = rough(q / (17.0 * large), 17.0 * large);
    let sum = most + (a.x - 0.5) * 2.4;
    // Small curls can't fill this.
    if sum < -0.55 { return Flame(0.0, 0.0); }
    let b = rough((q.zyx + (a.xzw - 0.5) * 4.0 * large) / (6.1 * large), 6.1 * large);
    let body = sum + (b.x - 0.5) * 1.8;
    let much = smoothstep(0.05, 0.60, body) * smoothstep(PUFF, 0.75, out);
    if much <= 0.0 { return Flame(0.0, 0.0); }
    // Where it gets thicker towards the light, it stands in its own shadow.
    let c = rough((q + g.to_light * 1.7 * large) / (17.0 * large), 17.0 * large);
    let lit = clamp(0.55 + (a.x - c.x) * 4.5 + dot(off, g.to_light) / box.a.w * 0.30, 0.15, 1.2);
    return Flame(lit, much * box.b.x * 3.6 / box.a.w);
}

const STEPS: i32 = 72;

@fragment
fn fragment(seen: Seen) -> Drawn {
    let box = boxes[seen.which];
    var ray = ray_into(seen.clip, box);
    if ray.end <= ray.begin { discard; }
    pixel_shows = ray.begin * f32(g.fire_step) / g.focal;
    let tree = box.page == TREE;
    let smoke = box.page == SMOKE;
    let jet = box.page == JET;
    let soot = box.page == SOOT;
    var step = max(select(0.12, 0.28, tree), ray.begin * 0.011);
    if smoke {
        ray = in_column(ray, box);
        if ray.end <= ray.begin { discard; }
        step = max(1.0, ray.begin * 0.025);
    }
    if soot {
        ray = in_round(ray, box.a.xyz, box.a.w * PUFF);
        if ray.end <= ray.begin { discard; }
        step = max(box.a.w * 0.30, ray.begin * 0.035);
    }
    var one: End;
    var two: End;
    if jet {
        one = jets[u32(box.a.x)];
        two = jets[u32(box.a.x) + 1u];
        let wide = max(one.wide, two.wide);
        ray = in_piece(ray, one, two, wide * REACH);
        if ray.end <= ray.begin { discard; }
        step = max(wide * 0.10, ray.begin * 0.004);
    }
    step *= g.coarse;
    // Whole steps between both ends, or the place of the last one would show as a pattern.
    step = (ray.end - ray.begin) / clamp(ceil((ray.end - ray.begin) / step), 1.0, select(f32(STEPS), 40.0, smoke));
    sees = max(pixel_shows, step * 0.25);
    // Light on smoke: of the sky, the sun, and the fire below.
    let day = (ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.8 + g.light * 0.10) * mix(vec3f(0.27, 0.255, 0.245), vec3f(0.62, 0.62, 0.63), box.b.w)
        // Only fire is too bright for eyes in the dark.
        / dazzled(exposure.x);
    let below = vec3f(1.0, 0.34, 0.09) * box.b.z;
    let around = seen.around * select(0.055, 0.22, smoke) / (4.0 * PI);
    // Smoke of a breath is black, and at first the fire still shines in it.
    let on_puff = (ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.055 + g.light * 0.0065) / dazzled(exposure.x);
    let in_puff = vec3f(1.0, 0.30, 0.07) * box.b.y * 1.2;
    // Soot in a jet takes a little of it, too.
    let on_soot = (ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.055 + g.light * 0.003) * f32(jet) / dazzled(exposure.x);
    var t = ray.begin + step * grain(floor(seen.clip.xy));
    var light = vec3f(0.0);
    var left = 1.0;
    var mean = 0.0;
    for (var i = 0; i < STEPS && t < ray.end && left > 0.03; i++) {
        let p = g.eye + ray.way * t;
        var flame: Flame;
        var stride = step;
        if tree { flame = in_tree(box, p); } else if smoke { flame = in_smoke(box, p); } else if soot { flame = in_soot(box, p); } else if jet {
            flame = in_jet(one, two, p);
            // Its surface needs the closest look.
            stride *= mix(0.45, 1.7, smoothstep(0.05, 0.60, abs(deep - 0.08)));
        } else { flame = on_land(box, p); }
        // Most of a box is empty, and the edges of flames are soft.
        if flame.thick <= 0.0 && !jet { stride *= 1.5; }
        if flame.thick > 0.001 {
            let gone = 1.0 - exp(-flame.thick * stride);
            if smoke { light += left * gone * (day * flame.heat + below * exp(-(p.y - box.a.y) * 0.22) + around); } else if soot { light += left * gone * (on_puff * flame.heat + in_puff + around); } else { light += left * gone * (hot(flame.heat) + on_soot); }
            let hides = gone * select(0.45, 1.0, smoke || jet || soot);
            mean += left * hides * t;
            left *= 1.0 - hides;
        }
        t += stride;
    }
    let covers = 1.0 - left;
    if covers < 0.002 { discard; }
    var pace = select(vec3f(0.0, RISES, 0.0), vec3f(g.wind.x * 0.6, SMOKE_RISES, g.wind.y * 0.6), smoke);
    if jet { pace = (one.velocity + two.velocity) * 0.5; }
    if soot { pace = box.c.xyz; }
    // What stands behind thin smoke would blur if it moved with it.
    let moves = select(select(1.0, smoothstep(0.25, 0.85, covers), jet || soot), 0.12, smoke);
    return drawn(ray, light, left, mean, pace, moves);
}
