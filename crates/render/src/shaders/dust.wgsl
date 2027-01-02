//use shadows
//use cloud_shadow
//use air
// What flies up where something hits the land. Nothing keeps the parts of a burst: where each one is follows from its
// number and the time. The first ones are soft clouds, and the others pieces that fall down again.

@group(1) @binding(0) var depth_map: texture_depth_2d;
@group(1) @binding(1) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(2) var shade_map: texture_2d_array<f32>;
@group(1) @binding(3) var cloud_shade: texture_2d<f32>;
@group(1) @binding(4) var air: texture_3d<f32>;
@group(1) @binding(5) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(6) var<storage, read> bursts: array<Burst>;

struct Burst {
    // From the eye.
    at: vec3f,
    age: f32,
    out: vec3f,
    wide: f32,
    along: vec3f,
    strong: f32,
    seed: u32,
    stuff: u32,
    // 1 if only wind moves it.
    blown: u32,
    free: f32,
}

// The same number is in `frame.rs`.
const EACH: u32 = 64u;
const SOFT: u32 = 26u;
const EARTH: u32 = 0u;
const LEAVES: u32 = 3u;
const WATER: u32 = 4u;
const SCALES: u32 = 5u;
const AIR: u32 = 6u;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) away: vec3f,
    @location(1) spot: vec2f,
    @location(2) @interpolate(flat) light: vec3f,
    @location(3) @interpolate(flat) sun: f32,
    @location(4) @interpolate(flat) much: f32,
    @location(5) @interpolate(flat) luck: vec3f,
    @location(6) @interpolate(flat) color: vec3f,
    // Metres across, and 1 for a piece, 2 for a streak of air, or less than 0 for a cloud of that.
    @location(7) @interpolate(flat) size: vec2f,
    // Metres in front of the eye, as in the map of depths.
    @location(8) deep: f32,
    // The surface of the water that it comes from, or far below, from the eye.
    @location(9) @interpolate(flat) level: f32,
}

fn dust_color(stuff: u32) -> vec4f {
    // The last number says how thick it is.
    switch stuff {
        case 0u: { return vec4f(0.235, 0.180, 0.120, 0.95); }
        case 1u: { return vec4f(0.520, 0.430, 0.300, 1.10); }
        case 2u: { return vec4f(0.370, 0.350, 0.315, 1.20); }
        case 3u: { return vec4f(0.230, 0.220, 0.150, 0.30); }
        case 4u: { return vec4f(0.780, 0.820, 0.850, 0.62); }
        case 5u: { return vec4f(0.300, 0.250, 0.200, 0.13); }
        default: { return vec4f(0.860, 0.890, 0.920, 0.17); }
    }
}

fn piece_color(stuff: u32, luck: f32) -> vec3f {
    switch stuff {
        // Some clods have grass on them.
        case 0u: { return select(vec3f(0.085, 0.060, 0.038) * (0.6 + 0.9 * luck), vec3f(0.085, 0.120, 0.030), luck > 0.72); }
        case 1u: { return vec3f(0.420, 0.340, 0.230) * (0.7 + 0.5 * luck); }
        case 2u: { return vec3f(0.300, 0.285, 0.260) * (0.5 + 0.9 * luck); }
        case 3u: { return mix(vec3f(0.060, 0.130, 0.022), vec3f(0.150, 0.190, 0.035), luck); }
        // Dark ones from the back, pale ones from the belly, and some with torn skin on them.
        case 5u: { return select(select(vec3f(0.022, 0.060, 0.026), vec3f(0.240, 0.215, 0.110), luck > 0.55), vec3f(0.105, 0.016, 0.011), luck > 0.80); }
        default: { return vec3f(0.80, 0.85, 0.88); }
    }
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) which: u32) -> Seen {
    let burst = bursts[which / EACH];
    let number = which % EACH;
    let corner = vec2f(f32(i == 1u || i == 2u || i == 4u), f32(i == 2u || i == 4u || i == 5u)) * 2.0 - 1.0;
    var seen: Seen;
    seen.clip = vec4f(0.0, 0.0, -1.0, 1.0);
    let luck = random3(vec3u(burst.seed, number, 11u));
    let more = random3(vec3u(burst.seed, number, 77u));
    let t = burst.age;
    let strong = burst.strong;
    let out = burst.out;
    let side = normalize(cross(out, select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(out.y) > 0.8)));
    let turn = 2.0 * PI * luck.x;
    let ring = side * cos(turn) + cross(out, side) * sin(turn);
    let root = sqrt(burst.wide);
    let world = g.eye;
    let soft = number < SOFT;
    // A weak burst has fewer parts.
    if soft && f32(number) > 4.0 + 22.0 * strong { return seen; }
    if !soft && f32(number - SOFT) > (0.12 + 0.88 * strong) * f32(EACH - SOFT) { return seen; }

    var middle = burst.at;
    var size = 0.0;
    var much = 0.0;
    var pull = vec3f(0.0);
    if soft {
        let look = dust_color(burst.stuff);
        // The air stops it soon, and then it drifts.
        let start = (out * (0.15 + 0.75 * luck.y) + ring * (0.7 + 0.7 * more.x)) * (1.6 + 5.0 * strong) * root * (0.35 + 0.9 * luck.z)
            + burst.along * (0.12 + 0.40 * more.y);
        let slows = 0.34 + 0.12 * root;
        let falls = select(-0.10 * t, 2.6 * strong * root * t - 3.6 * t * t, burst.stuff == WATER);
        middle += start * slows * (1.0 - exp(-t / slows)) + vec3f(g.wind.x, 0.0, g.wind.y) * 0.16 * t * saturate(t)
            + vec3f(0.0, 0.35 * root * (1.0 - exp(-t)) + falls, 0.0);
        var life = (1.1 + 2.3 * luck.y) * (0.55 + 0.75 * strong) * select(1.0, 0.42, burst.stuff == WATER);
        let blown = burst.blown == 1u;
        if burst.stuff == AIR {
            // It goes on straight, and opens like a ring of smoke.
            let slow = 0.30;
            middle = burst.at + ring * (burst.wide * (0.35 + 0.35 * more.x + 1.1 * (1.0 - exp(-t * 3.0))))
                + burst.along * ((0.55 + 0.75 * luck.y) * slow * (1.0 - exp(-t / slow)));
            life = 0.30 + 0.45 * luck.z;
        } else if blown {
            // It doesn't come out of one place. The air runs apart over the ground, and lifts a veil from it.
            let slow = 0.45;
            let runs = ring * (length(burst.along) * (0.35 + 0.5 * more.x)) + burst.along * (0.5 + 0.8 * luck.y);
            middle = burst.at + ring * (burst.wide * 1.3 * sqrt(luck.z)) + runs * (slow * (1.0 - exp(-t / slow)))
                + vec3f(g.wind.x, 0.0, g.wind.y) * 0.16 * t * saturate(t)
                + out * (burst.wide * ((0.05 + 0.10 * more.y) + (0.10 + 0.35 * more.y) * (1.0 - exp(-1.6 * t))));
            life = (0.55 + 0.95 * luck.y) * select(1.0, 0.6, burst.stuff == WATER);
        }
        if t >= life { return seen; }
        size = burst.wide * (0.30 + 0.36 * more.z) * (0.60 + 2.1 * (1.0 - exp(-t * 1.8))) * (0.55 + 0.55 * strong);
        // Skin gives far less dust than earth.
        if burst.stuff == SCALES { size *= 0.55; }
        let left = 1.0 - t / life;
        much = look.a * (0.45 + 0.55 * strong) * smoothstep(0.0, 0.04, t) * left * (0.35 + 0.65 * left);
        if blown && burst.stuff != AIR { much *= 0.36 * strong * smoothstep(0.0, 0.14, t); }
        seen.color = look.rgb;
    } else {
        // Wind takes blades of grass along, but no clods and no stones.
        let blown = burst.blown == 1u && burst.stuff != AIR;
        let leaf = burst.stuff == LEAVES && (blown || number % 4u != 0u) || blown && burst.stuff == EARTH;
        if blown && !leaf && burst.stuff != WATER { return seen; }
        var life = 3.4 + 1.2 * luck.y;
        if burst.stuff == AIR {
            // Fine drops that the air takes along draw streaks.
            let slow = 0.16 + 0.14 * luck.z;
            let start = burst.along * (0.9 + 1.5 * luck.y) + ring * (length(burst.along) * 0.35 * more.x);
            middle += ring * (burst.wide * sqrt(luck.z) * 0.9) + start * (slow * (1.0 - exp(-t / slow)));
            pull = start * exp(-t / slow);
            size = burst.wide * (0.010 + 0.010 * more.z);
            life = 0.22 + 0.34 * more.y;
        } else if leaf {
            // Shaken out of the crown, they sail down.
            let own = more.x * 40.0;
            let sway = vec3f(sin(t * 3.1 + own), 0.25 * cos(t * 6.2 + 2.0 * own), cos(t * 2.7 + own * 1.7)) * 0.4 * saturate(t);
            middle += (ring * (0.4 + 2.0 * luck.z) + out * 1.6 * more.y + vec3f(0.0, 2.4 * luck.y, 0.0)) * burst.wide * 0.8;
            middle += burst.along * 0.25 * (1.0 - exp(-t * 2.0)) + sway + vec3f(g.wind.x, 0.0, g.wind.y) * 0.3 * t * saturate(t);
            middle.y -= (0.9 + 0.8 * more.z) * t * saturate(0.4 + t);
            size = 0.05 + 0.05 * more.y;
            if blown && burst.stuff == EARTH {
                middle += burst.along * (0.35 + 0.5 * luck.z) * 0.5 * (1.0 - exp(-t * 2.0));
                size *= 0.6;
                life = 0.9 + 1.2 * luck.y;
            }
        } else {
            let way = normalize(out * (0.35 + luck.y) + ring * (0.25 + 0.9 * more.x));
            var start = way * (2.0 + 5.5 * strong) * (0.35 + luck.z) * root * select(1.0, 1.35, burst.stuff == WATER)
                + burst.along * (0.25 + 0.55 * more.y) + vec3f(0.0, 1.0, 0.0);
            if blown {
                // Spray that the wind tears off the waves stays low.
                start = ring * (length(burst.along) * (0.3 + 0.8 * luck.z)) + burst.along * (0.4 + 0.8 * more.y) + out * (0.6 + 2.6 * luck.y) * root;
                middle += ring * (burst.wide * 1.2 * sqrt(more.x));
            }
            // It lies still where it comes down.
            let ground = max(burst.at.y + world.y - land_at(burst.at.xz + world.xz), 0.0) + 0.05;
            let lands = (start.y + sqrt(max(start.y * start.y + 19.62 * ground, 0.0))) / 9.81;
            let flown = min(t, lands);
            middle += start * flown - vec3f(0.0, 4.905 * flown * flown, 0.0);
            pull = start - vec3f(0.0, 9.81 * flown, 0.0);
            size = burst.wide * (0.020 + 0.085 * more.y * more.y * more.y) * (0.7 + 0.6 * strong);
            if burst.stuff == SCALES { size = burst.wide * (0.018 + 0.030 * more.y); }
            if burst.stuff == WATER {
                life = lands;
                // Higher than earth, and finer.
                size *= 0.45;
            }
        }
        if t >= life { return seen; }
        // Nothing lies below the ground.
        middle.y = max(middle.y, land_at(middle.xz + world.xz) - world.y + 0.3 * size);
        much = smoothstep(life, life - select(0.6, 0.15, burst.stuff == WATER), t) * select(1.0, 0.75, burst.stuff == WATER);
        if burst.stuff == AIR { much = 0.42 * strong * smoothstep(0.0, 0.05, t) * square(1.0 - t / life); }
        seen.color = piece_color(select(burst.stuff, LEAVES, leaf), more.z);
    }
    let far = length(middle);
    // Nobody wants the whole screen full of it.
    if soft { much *= smoothstep(size * 0.3, size * 1.5, far); }
    if burst.blown == 1u && !soft { much *= smoothstep(1.5, 5.0, far); }
    // Never smaller than a pixel, but fainter instead.
    let wide = max(size, 0.7 * far / g.focal);
    much *= square(size / wide);
    if much < 0.004 || far < g.near { return seen; }
    let way = middle / far;
    var right = normalize(cross(vec3f(0.0, 1.0, 0.0), way + vec3f(1e-4, 0.0, 0.0)));
    var up = cross(way, right);
    var long = 1.0;
    if !soft && (burst.stuff == WATER || burst.stuff == AIR) {
        // Drops are streaks along their way.
        let flat = pull - way * dot(pull, way) + right * 1e-3;
        up = normalize(flat);
        right = cross(up, way);
        long = 1.0 + min(length(flat) * select(0.022, 0.050, burst.stuff == AIR) / wide, select(5.0, 40.0, burst.stuff == AIR));
    }
    seen.away = middle + (right * corner.x + up * corner.y * long) * wide;
    seen.clip = g.clip * vec4f(seen.away, 1.0);
    seen.deep = seen.clip.w;
    seen.level = select(-1e6, burst.at.y, burst.stuff == WATER);
    seen.spot = corner;
    seen.light = ambient_on(vec3f(0.0, 1.0, 0.0));
    seen.sun = sun_on(middle, vec3f(0.0, 1.0, 0.0), false, vec2f(f32(which), 3.0), 1) * cloud_shadow(middle + world);
    seen.much = much;
    seen.luck = luck;
    seen.size = vec2f(size, select(select(1.0, 2.0, burst.stuff == AIR), select(0.0, -1.0, burst.stuff == AIR), soft));
    return seen;
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4f {
    let far = length(seen.away);
    let way = seen.away / far;
    let uv = seen.clip.xy / g.size;
    let sun = g.light * seen.sun;
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), way + vec3f(1e-4, 0.0, 0.0)));
    let up = cross(way, right);
    if seen.size.y > 1.5 {
        let shape = square(saturate(1.0 - seen.spot.x * seen.spot.x)) * saturate(1.0 - seen.spot.y * seen.spot.y);
        let alpha = seen.much * shape;
        if alpha < 0.002 { discard; }
        let light = seen.color / PI * (sun * (0.5 + 0.8 * pow(saturate(dot(way, g.to_light)), 6.0)) + ambient_on(vec3f(0.0, 1.0, 0.0)));
        return vec4f(through_air(light, uv, far) * alpha, 1.0 - alpha);
    }
    if seen.size.y > 0.5 {
        // A piece with corners, which tumbles as it flies.
        let turn = atan2(seen.spot.y, seen.spot.x) + seen.luck.x * 6.0 + g.time * (seen.luck.y - 0.5) * 9.0;
        let edge = 0.74 + 0.14 * cos(3.0 * turn + seen.luck.z * 6.0) + 0.10 * cos(5.0 * turn);
        let r = length(seen.spot);
        let soft = fwidth(r) + 0.02;
        let alpha = seen.much * smoothstep(edge + soft, edge - soft, r);
        if alpha <= 0.0 { discard; }
        let n = normalize(right * seen.spot.x + up * seen.spot.y - way * 0.8);
        let light = seen.color / PI * (sun * saturate(0.2 + 0.8 * dot(n, g.to_light)) + ambient_on(n));
        return vec4f(through_air(light, uv, far) * alpha, 1.0 - alpha);
    }
    let round = 1.0 - dot(seen.spot, seen.spot);
    if round <= 0.0 { discard; }
    let gap = g.near / max(textureLoad(depth_map, vec2u(seen.clip.xy), 0), 1e-7) - seen.deep;
    let q = seen.spot * 0.21 + seen.luck.xy * 9.0 + g.time * 0.02;
    let lumps = textureSampleLevel(noise_map, smooth_repeat, q, 1.0);
    let small = textureSampleLevel(noise_map, smooth_repeat, q * 3.3 + 0.37, 1.0);
    var shape = smoothstep(0.0, 0.8, round * 1.1 + (lumps.r * 0.8 + small.b * 0.6 - 1.05) * 1.3);
    // Mist in the air is only a veil with holes in it.
    if seen.size.y < 0.0 { shape = round * round * smoothstep(0.35, 0.95, lumps.r * 0.6 + small.b * 0.5); }
    let alpha = saturate(seen.much * shape * smoothstep(0.0, 0.5, round) * smoothstep(0.0, 0.6 * seen.size.x, gap)
        * smoothstep(0.0, 0.7 * seen.size.x, seen.away.y - seen.level));
    // Like a ball of it: bright where the sun is, and light comes through at its rim.
    let n = normalize(right * seen.spot.x + up * seen.spot.y - way * sqrt(round));
    let through = 0.35 * pow(saturate(dot(way, g.to_light)), 4.0);
    let lit = sun * (0.35 + 0.5 * saturate(0.5 + 0.5 * dot(n, g.to_light)) + through);
    let light = seen.color / PI * (lit + ambient_on(n) * 0.9) * (0.75 + 0.5 * lumps.r);
    return vec4f(through_air(light, uv, far) * alpha, 1.0 - alpha);
}
