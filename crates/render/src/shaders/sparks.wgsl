//use burnt
//use heat
//use boxes
//use jets
// Sparks and burning leaves above what burns, and sparks that fly with the breath of a dragon, with balls of fire, and from
// dragons that burn.
// Nothing keeps them: where each one is follows from its number and the time.

@group(1) @binding(0) var<storage, read> boxes: array<Box>;
@group(1) @binding(1) var flame_map: texture_2d<f32>;
// The boxes with sparks: first trees, then land, and then balls of fire. Then for each jet, where its ends begin, its
// own number, and the bits of the seconds that its drops burn.
@group(1) @binding(2) var<storage, read> sparkling: array<u32>;
@group(1) @binding(3) var depth_map: texture_depth_2d;

@group(1) @binding(4) var<storage, read> jets: array<End>;

// How many of them are trees, land, and balls of fire.
var<immediate> many: vec3u;

// Sparks of a tree, of a box of land, of a ball of fire, and of a jet.
const EACH: vec4u = vec4u(40u, 9u, 128u, 130u);
// Those that a ball sheds on its way. The others fly when it bursts, and the last ones of them are burning clods.
const SHED: u32 = 34u;
const CLODS: u32 = 24u;
// Ends of a jet, see `jets.rs`.
const ENDS: u32 = 11u;
// How many numbers each jet has in `sparkling`. `shader.rs` puts in the one of `jets.rs`.
const SPARK_NUMBERS: u32 = 3u;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) light: vec3f,
}

struct Spark {
    luck: vec3f,
    more: vec3f,
    start: vec3f,
    falls: bool,
}

/// Where it is some seconds after it began.
fn flown(s: Spark, t: f32) -> vec3f {
    let own = s.more.x * 40.0;
    let wind = vec3f(g.wind.x, 0.0, g.wind.y) * 0.55 * t * saturate(t);
    if s.falls {
        // Leaves sail to and fro on their way down.
        let sway = vec3f(sin(t * 3.1 + own), 0.25 * cos(t * 6.2 + 2.0 * own), cos(t * 2.7 + own * 1.7)) * 0.5 * saturate(t);
        return s.start + sway + wind - vec3f(0.0, (0.9 + 0.8 * s.luck.z) * t, 0.0);
    }
    let up = (2.6 + 5.0 * s.luck.z * s.luck.z) * t * (1.0 - 0.13 * t);
    let curl = vec3f(sin(t * 4.3 + own) + 0.4 * sin(t * 11.0 + own * 2.1), 0.0, cos(t * 3.7 + own * 1.3) + 0.4 * cos(t * 9.7 + own)) * 0.22 * (0.3 + t);
    return s.start + curl + wind + vec3f((s.more.y - 0.5) * t * 1.6, up, (s.more.z - 0.5) * t * 1.6);
}

/// Where a spark of a jet is at some age, and how hot. It flies with the drops, and leaves them to the side.
fn in_jet(first: u32, luck: vec3f, more: vec3f, age: f32) -> vec4f {
    var i = first;
    while i < first + ENDS - 2u && jets[i + 1u].age < age { i++; }
    let a = jets[i];
    let b = jets[i + 1u];
    let t = saturate((age - a.age) / max(b.age - a.age, 1e-3));
    let along = normalize(mix(a.along, b.along, t));
    let side = normalize(mix(a.side, b.side, t));
    let turn = luck.x * 2.0 * PI + sin(age * 9.0 + more.x * 40.0) * 0.5;
    let out = mix(a.wide, b.wide, t) * (0.40 + 1.70 * luck.y * smoothstep(0.0, 0.5, age));
    let own = abs(a.size);
    let flutter = vec3f(sin(age * 21.0 + more.y * 50.0), cos(age * 17.0 + more.x * 50.0), sin(age * 19.0 + more.z * 50.0)) * 0.35 * age * own;
    // Some are heavy and fall, and others rise with the hot gas.
    let sinks = vec3f(0.0, (more.y - 0.55) * 5.0 * age * age * own, 0.0);
    let there = mix(a.much, b.much, t) * smoothstep(a.age - 0.001, a.age, age) * step(age, jets[first + ENDS - 1u].age);
    return vec4f(mix(a.at, b.at, t) + (side * cos(turn) + cross(along, side) * sin(turn)) * out + flutter + sinks, there);
}

// The least half width of a spark in pixels. It fades to its sides, so what shines is about half of that. With less, one
// that flies at a slant would hit some pixels and miss others, and look like a string of beads.
const LEAST_WIDE: f32 = 1.25;

/// A thin quad from one place to another, and never thinner than a pixel, but darker instead.
fn streak(corner: u32, now: vec3f, before: vec3f, size: f32, light: vec3f) -> Seen {
    let far = length(now);
    // One that passes close to the eye is out of focus, and neither a beam nor a line across the whole picture.
    let pixel = far / g.focal;
    let own = max(min(size, 0.0035 * far), 0.7 * pixel);
    let wide = max(own, LEAST_WIDE * pixel);
    let flew = now - before;
    let then = now - flew * min(1.0, 0.07 * far / max(length(flew), 1e-4));
    let along = now - then + vec3f(0.0, 1e-4, 0.0);
    let side = normalize(cross(along, now)) * wide;
    let ahead = normalize(cross(side, now)) * wide;
    let turned = ahead * sign(dot(ahead, along) + 1e-9);
    let i = vec2f(f32(corner & 1u), f32(corner >> 1u)) * 2.0 - 1.0;
    let p = select(then - turned, now + turned, i.y > 0.0) + side * i.x;
    return Seen(g.clip * vec4f(p, 1.0), i, light * square(min(size / own, 1.0)) * own / wide * smoothstep(0.25, 1.3, far));
}

fn of_jet(corner: u32, which: u32) -> Seen {
    let nothing = Seen(vec4f(0.0), vec2f(0.0), vec3f(0.0));
    let place = many.x + many.y + many.z + which / EACH.w * SPARK_NUMBERS;
    let first = sparkling[place];
    let number = which % EACH.w;
    let key = vec3u(sparkling[place + 1u] * 7919u + 5u, number, number * 31u);
    let lasts = bitcast<f32>(sparkling[place + 2u]);
    // Each flies once through the jet, and is another one after that.
    let turns = g.time / lasts + random3(key).x * 7.0;
    let age = fract(turns);
    let luck = random3(key + vec3u(u32(turns), 71u, 3u));
    let more = random3(key + vec3u(u32(turns), 17u, 9u));
    let now = in_jet(first, luck, more, age);
    // As long as the way that it flies while an eye keeps a picture.
    let then = in_jet(first, luck, more, max(age - 0.018 / lasts, 0.0));
    // Many burn up before the end.
    let left = saturate((0.45 + 0.55 * luck.z - age) * 4.0);
    if now.w * left < 0.01 { return nothing; }
    let light = hot(mix(0.62, 0.95, luck.z * left)) * now.w * left * smoothstep(0.02, 0.12, age) * 2.6;
    return streak(corner, from_eye(now.xyz), from_eye(then.xyz), (0.007 + 0.016 * more.z * more.z) * sqrt(abs(jets[first].size)), light * 1.5);
}

/// Sparks and burning clods that fly from where breath lands on a dragon.
fn of_splash(corner: u32, number: u32, box: Box) -> Seen {
    let nothing = Seen(vec4f(0.0), vec2f(0.0), vec3f(0.0));
    let slow = sqrt(box.d.z);
    let key = vec3u(u32(box.d.x * 65536.0), number * 7919u, number * 31u);
    var luck = random3(key);
    // The less lands there, the fewer fly.
    if luck.z > box.b.w * 1.15 { return nothing; }
    let clod = number < CLODS;
    let life = slow * select(0.18 + 0.50 * luck.y, 0.7 + 0.7 * luck.y, clod);
    let turns = g.time / life + luck.x * 7.0;
    let t = fract(turns) * life;
    luck = random3(key + vec3u(u32(turns), 71u, 3u));
    let more = random3(key + vec3u(u32(turns), 17u, 9u));
    let turn = luck.x * 2.0 * PI;
    let high = luck.y * 2.0 - 1.0;
    let round = vec3f(cos(turn) * sqrt(1.0 - high * high), high, sin(turn) * sqrt(1.0 - high * high));
    // Along the sheet, and some of them back.
    let side = round - box.b.xyz * dot(round, box.b.xyz) * 0.75;
    let way = normalize(side + box.b.xyz * (0.55 * more.x - 0.35) + vec3f(0.0, 1e-3, 0.0));
    let fast = select(9.0 + 22.0 * more.y * more.y, 4.0 + 8.0 * more.y, clod) * slow;
    let brakes = select(3.2, 0.7, clod) / slow;
    // The air takes what flies off a dragon, and sparks sooner than clods.
    let stays = select(1.6, 0.6, clod) / slow;
    let falls = select(1.5, 4.9, clod);
    let before = max(t - select(0.012, 0.028, clod), 0.0);
    var places = array<vec3f, 2>(vec3f(0.0), vec3f(0.0));
    for (var i = 0; i < 2; i++) {
        let s = select(before, t, i == 0);
        let left_behind = box.c.xyz * (s - (1.0 - exp(-stays * s)) / stays);
        let curl = vec3f(sin(s * 17.0 + more.z * 40.0), cos(s * 15.0 + more.x * 40.0), cos(s * 13.0 + luck.z * 40.0)) * 0.35 * s * select(1.0, 0.0, clod);
        places[i] = box.a.xyz + round * 0.25 * box.a.w + way * fast * (1.0 - exp(-brakes * s)) / brakes - left_behind - vec3f(0.0, falls * s * s, 0.0) + curl;
    }
    let left = 1.0 - t / life;
    let size = select(0.013 + 0.020 * more.z, 0.040 + 0.055 * more.z, clod) * slow;
    let light = hot(mix(0.55, 1.0, sqrt(left))) * smoothstep(0.0, 0.3, left) * smoothstep(0.0, 0.04, t) * select(2.4, 1.6, clod);
    return streak(corner, from_eye(places[0]), from_eye(places[1]), size, light);
}

/// Embers that a dragon leaves behind while it burns.
fn of_body(corner: u32, number: u32, box: Box) -> Seen {
    let nothing = Seen(vec4f(0.0), vec2f(0.0), vec3f(0.0));
    let slow = sqrt(box.c.w);
    let key = vec3u(u32(box.d.w * 65536.0), number * 7919u, number * 31u);
    var luck = random3(key);
    if luck.z > box.e.w * 0.5 { return nothing; }
    let life = slow * (0.35 + 0.9 * luck.y);
    let turns = g.time / life + luck.x * 7.0;
    let t = fract(turns) * life;
    luck = random3(key + vec3u(u32(turns), 71u, 3u));
    let more = random3(key + vec3u(u32(turns), 17u, 9u));
    let start = mix(box.a.xyz, box.b.xyz, luck.x) + (more - 0.5) * 2.0 * box.a.w;
    let before = max(t - 0.013, 0.0);
    var places = array<vec3f, 2>(vec3f(0.0), vec3f(0.0));
    for (var i = 0; i < 2; i++) {
        let s = select(before, t, i == 0);
        // It loses the speed of the dragon.
        let left_behind = box.e.xyz * (s - (1.0 - exp(-3.0 * s)) / 3.0);
        let curl = vec3f(sin(s * 12.0 + more.x * 30.0), sin(s * 9.0 + more.y * 30.0), cos(s * 11.0 + more.z * 30.0)) * 0.7 * s * box.c.w;
        places[i] = start - left_behind + curl + vec3f(0.0, (luck.y * 3.2 - 1.2) * s, 0.0);
    }
    let left = 1.0 - t / life;
    let light = hot(mix(0.50, 0.92, left * luck.z + 0.2 * left)) * smoothstep(0.0, 0.3, left) * smoothstep(0.0, 0.05, t) * 2.2;
    return streak(corner, from_eye(places[0]), from_eye(places[1]), (0.012 + 0.022 * more.z) * slow, light);
}

/// Embers that a ball of fire sheds, and what it throws around where it bursts.
fn of_ball(corner: u32, which: u32) -> Seen {
    let nothing = Seen(vec4f(0.0), vec2f(0.0), vec3f(0.0));
    let box = boxes[sparkling[many.x + many.y + which / EACH.z]];
    let number = which % EACH.z;
    if box.page == SPLASH { return of_splash(corner, number, box); }
    if box.page == BODY { return of_body(corner, number, box); }
    let key = vec3u(u32(box.d.x * 65536.0), number * 7919u, number * 31u);
    var luck = random3(key);
    let large = box.d.z;
    let slow = sqrt(large);
    let burst = box.page == BLAST;
    if number >= SHED {
        let t = box.b.w;
        let clod = number >= EACH.z - CLODS;
        let life = slow * select(0.35 + 1.5 * luck.y * luck.y, 0.9 + 1.1 * luck.y, clod);
        if !burst || t > life { return nothing; }
        let more = random3(key + vec3u(17u, 3u, 5u));
        let out = normalize(box.a.xyz - box.b.xyz + vec3f(0.0, 1e-3, 0.0));
        let turn = luck.x * 2.0 * PI;
        let high = more.y * 2.0 - 1.0;
        let way = normalize(vec3f(cos(turn) * sqrt(1.0 - high * high), high, sin(turn) * sqrt(1.0 - high * high)) + out * 0.85);
        let fast = select(11.0 + 34.0 * more.x * more.x, 9.0 + 13.0 * more.x, clod) * slow;
        let brakes = select(2.4, 0.5, clod) / slow;
        let falls = select(2.6, 4.9, clod);
        let curl = vec3f(sin(t * 9.0 + more.z * 40.0), 0.0, cos(t * 8.0 + luck.z * 40.0)) * 0.5 * t * select(1.0, 0.0, clod);
        let before = max(t - select(0.018, 0.045, clod), 0.0);
        var places = array<vec3f, 2>(vec3f(0.0), vec3f(0.0));
        for (var i = 0; i < 2; i++) {
            let s = select(before, t, i == 0);
            let wind = vec3f(g.wind.x, 0.0, g.wind.y) * 0.4 * s * saturate(s);
            places[i] = box.b.xyz + out * 0.5 * large + way * fast * (1.0 - exp(-brakes * s)) / brakes - vec3f(0.0, falls * s * s, 0.0) + curl + wind;
        }
        let left = 1.0 - t / life;
        let size = select(0.016 + 0.024 * more.z, 0.05 + 0.06 * more.z, clod) * slow;
        let light = hot(mix(0.50, 1.0, sqrt(left))) * smoothstep(0.0, 0.25, left) * select(2.4, 1.7, clod);
        return streak(corner, from_eye(places[0]), from_eye(places[1]), size, light);
    }
    if box.page == BALL && box.d.w > 0.5 {
        // It grows between the jaws, and draws sparks in.
        let life = slow * (0.22 + 0.25 * luck.y);
        let turns = g.time / life + luck.z * 7.0;
        luck = random3(key + vec3u(u32(turns), 71u, 3u));
        let left = 1.0 - fract(turns);
        let high = luck.y * 2.0 - 1.0;
        let turn = luck.x * 2.0 * PI + left * 1.6;
        let way = vec3f(cos(turn) * sqrt(1.0 - high * high), high, sin(turn) * sqrt(1.0 - high * high));
        let far = box.a.w * 0.6 + 1.5 * large * left * left;
        let light = hot(mix(1.0, 0.62, left)) * smoothstep(1.0, 0.7, left) * box.d.y * 1.8;
        let at = from_eye(box.a.xyz);
        return streak(corner, at + way * far, at + way * (far + 0.10 * large * left), 0.012 * slow, light);
    }
    // It leaves them behind on its way. Those of a ball that has just burst are still there.
    let over = select(0.0, box.b.w, burst);
    let life = slow * (0.30 + 0.75 * luck.y);
    let turns = g.time / life + luck.z * 7.0;
    let t = fract(turns) * life;
    if t < over || t - over > box.c.w { return nothing; }
    luck = random3(key + vec3u(u32(turns), 71u, 3u));
    let more = random3(key + vec3u(u32(turns), 17u, 9u));
    let start = select(box.a.xyz, box.b.xyz, burst) - box.c.xyz * (t - over);
    let before = max(t - 0.013, 0.0);
    var places = array<vec3f, 2>(vec3f(0.0), vec3f(0.0));
    for (var i = 0; i < 2; i++) {
        let s = select(before, t, i == 0);
        let off = (luck - 0.5) * large * (1.1 + 6.0 * s) + (more - 0.5) * large * sin(s * 13.0 + more.x * 30.0) * 0.5 * s;
        places[i] = start + off + box.c.xyz * 0.30 * (1.0 - exp(-3.5 * s)) / 3.5 - vec3f(0.0, (more.y - 0.3) * 5.0 * s * s, 0.0);
    }
    let left = 1.0 - t / life;
    let light = hot(mix(0.55, 0.98, left * luck.z + 0.3 * left)) * smoothstep(0.0, 0.3, left) * smoothstep(0.0, 0.05, t) * 2.2;
    return streak(corner, from_eye(places[0]), from_eye(places[1]), (0.012 + 0.024 * more.z) * slow, light);
}

@vertex
fn vertex(@builtin(vertex_index) corner: u32, @builtin(instance_index) which: u32) -> Seen {
    let nothing = Seen(vec4f(0.0), vec2f(0.0), vec3f(0.0));
    let trees = many.x;
    let boxed = trees * EACH.x + many.y * EACH.y;
    let balls = many.z * EACH.z;
    if which >= boxed + balls { return of_jet(corner, which - boxed - balls); }
    if which >= boxed { return of_ball(corner, which - boxed); }
    let tree = which < trees * EACH.x;
    let own = select(which - trees * EACH.x, which, tree);
    let each = select(EACH.y, EACH.x, tree);
    let box = boxes[sparkling[select(trees, 0u, tree) + own / each]];
    let number = own % each;
    // The same box must have the same sparks in every frame, whatever its place in the list.
    let key = bitcast<vec3u>(vec3i(floor(select(box.low, box.a.xyz, tree) * 4.0)));
    var luck = random3(key ^ vec3u(number * 7919u, number, number * 31u));
    let falls = tree && luck.x > 0.55;
    let life = select(0.9 + 1.7 * luck.y, 2.6 + 2.0 * luck.y, falls);
    let turns = g.time / life + luck.z * 7.0;
    let t = fract(turns) * life;
    let more = random3(key + vec3u(u32(turns), number, 17u));
    luck = random3(key + vec3u(u32(turns), number, 71u));
    var spark = Spark(luck, more, vec3f(0.0), falls);
    var strong = 1.0;
    if tree {
        // From the part of the crown where the fire was when it began.
        let turn = luck.x * 2.0 * PI;
        let high = 0.32 + 0.60 * more.x;
        let out = sqrt(luck.y) * box.c.z * 0.9 * (1.0 - 0.5 * more.x * box.c.w);
        spark.start = box.a.xyz + vec3f(box.d.x, 1.0, box.d.y) * box.a.w * high + vec3f(cos(turn), 0.0, sin(turn)) * out;
        let far = fire_far(spark.start - box.b.xyz);
        let age = box.b.w - t - far / PACE;
        if far > box.c.x || far < box.c.y || age < 0.2 || age > 2.6 { return nothing; }
    } else {
        let p = mix(box.low.xz, box.high.xz, luck.xy);
        let here = textureSampleLevel(flame_map, smooth_clamp, on_map(box.page, box.a.xy, p), 0.0);
        spark.start = vec3f(p.x, box.a.w + here.x + here.y * (0.3 + 0.5 * more.x), p.y);
        strong = smoothstep(0.25, 0.9, here.y);
    }
    let left = 1.0 - t / life;
    let now = from_eye(flown(spark, t));
    // As long as the way that it flies while an eye keeps a picture.
    let then = from_eye(flown(spark, max(t - 0.022, 0.0)));
    let far = length(now);
    if strong < 0.01 || far > 220.0 { return nothing; }
    let size = select(0.008 + 0.012 * more.y, 0.030 + 0.03 * more.y, falls);
    let glows = select(mix(0.35, 0.92, sqrt(left)), 0.62 + 0.10 * sin(t * 17.0 + more.x * 30.0), falls);
    let light = hot(glows) * strong * smoothstep(0.0, 0.12, left) * smoothstep(0.0, 0.08, t) * select(1.6, 1.0, falls);
    return streak(corner, now, then, size, light);
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4f {
    if textureLoad(depth_map, vec2u(seen.clip.xy), 0) > seen.clip.z { discard; }
    // Bright and round at its head, with a tail that gets thin and dim.
    let back = saturate(0.5 - seen.at.y * 0.5);
    let thin = mix(1.0, 0.45, back);
    let side = smoothstep(1.0, 0.1, abs(seen.at.x) / thin);
    let much = side * smoothstep(1.0, 0.82, abs(seen.at.y)) * mix(1.35, 0.25, back);
    return vec4f(seen.light * much, 1.0);
}
