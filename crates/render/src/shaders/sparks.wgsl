//use burnt
//use heat
//use boxes
// Sparks and burning leaves above what burns. Nothing keeps them: where each one is follows from its number
// and the time.

@group(1) @binding(0) var<storage, read> boxes: array<Box>;
@group(1) @binding(1) var flame_map: texture_2d<f32>;
// The boxes with sparks: first trees, and then land.
@group(1) @binding(2) var<storage, read> sparkling: array<u32>;
@group(1) @binding(3) var depth_map: texture_depth_2d;

// How many of them are trees.
var<immediate> trees: u32;

// Sparks of a tree and of a box of land.
const EACH: vec2u = vec2u(40u, 9u);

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

@vertex
fn vertex(@builtin(vertex_index) corner: u32, @builtin(instance_index) which: u32) -> Seen {
    let nothing = Seen(vec4f(0.0), vec2f(0.0), vec3f(0.0));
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
    let size = select(0.012 + 0.014 * more.y, 0.035 + 0.03 * more.y, falls);
    // Never smaller than a pixel, but darker instead.
    let least = 0.7 * far / g.focal;
    let wide = max(size, least);
    let along = now - then + vec3f(0.0, 1e-4, 0.0);
    let side = normalize(cross(along, now)) * wide;
    let ahead = normalize(cross(side, now)) * wide;
    let turned = ahead * sign(dot(ahead, along) + 1e-9);
    let i = vec2f(f32(corner & 1u), f32(corner >> 1u)) * 2.0 - 1.0;
    let p = select(then - turned, now + turned, i.y > 0.0) + side * i.x;
    let glows = select(mix(0.35, 0.92, sqrt(left)), 0.62 + 0.10 * sin(t * 17.0 + more.x * 30.0), falls);
    let light = hot(glows) * strong * smoothstep(0.0, 0.12, left) * smoothstep(0.0, 0.08, t) * square(size / wide) * select(1.6, 1.0, falls);
    return Seen(g.clip * vec4f(p, 1.0), i, light);
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4f {
    if textureLoad(depth_map, vec2u(seen.clip.xy), 0) > seen.clip.z { discard; }
    let much = smoothstep(1.0, 0.2, length(seen.at * vec2f(1.0, 0.8)));
    return vec4f(seen.light * much, 1.0);
}
