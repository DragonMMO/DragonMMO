//use blades
//use surface
// Draws blades of grass.

@group(1) @binding(0) var<storage, read> blades: array<Blade>;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) color: vec3f,
    // How open it is, and how far up the blade.
    @location(2) shade: vec2f,
    @location(3) now: vec4f,
    @location(4) before: vec4f,
    // Close by: where this is on the head of a flower, from -1 to 1, or across a blade.
    @location(5) head: vec2f,
    // Colour of the head, and its luck. It is above 1 for blades, and above 2 far away.
    @location(6) @interpolate(flat) bloom: vec4f,
}

struct Bent {
    at: vec3f,
    along: vec3f,
}

// Half the size of a flower's head close by, in metres.
const HEAD: f32 = 0.016;

/// A point on a blade, which is a curve with three points.
fn curve(blade: Blade, t: f32, facing: vec2f, bend: f32, up: vec3f, time: f32, luck: f32) -> Bent {
    let wind = gust_at(blade.position.xz, 0.3, time);
    let speed = length(g.wind);
    let strong = 1.0 - exp(-speed * 0.12);
    let way = g.wind / max(speed, 0.01);
    let shiver = sin(time * (5.0 + 3.0 * luck) + luck * 40.0 + blade.position.x) * 0.10 * (0.3 + wind) * strong;
    let push = way * strong * (wind * wind * 1.15 + shiver) + facing * (bend * 0.75 + shiver);
    let lean = push / sqrt(1.0 + dot(push, push));
    let rise = sqrt(max(1.0 - dot(lean, lean), 0.05));
    let tip = (up * rise + vec3f(lean.x, 0.0, lean.y)) * blade.height;
    let middle = up * blade.height * 0.55 + tip * 0.10;
    let a = middle * t;
    let b = mix(middle, tip, t);
    return Bent(mix(a, b, t), normalize(b - a + up * 1e-4));
}

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> Seen {
    // The number says which blade, how many corners it has, and which one this is.
    let corner = i & 15u;
    let one = i >> 4u;
    let blade = blades[one];
    let kind = dot(vec3u(vec3u(one) >= FIRST.yzw), vec3u(1u));
    let last = CORNERS[kind] - 1u;
    let near = kind == 0u;
    let color = unpack4x8unorm(blade.color);
    let flower = color.a > 0.5;
    var t = f32(corner >> 1u) / f32(last >> 1u);
    // Flowers have a thin stem with a small head on top. From afar only the head is left.
    let from_top = (last >> 1u) - (corner >> 1u);
    let round_head = flower && kind < 2u;
    // With distance there are fewer flowers, and larger ones.
    let head = select(max(HEAD * 0.8, f32((blade.turn >> 16u) & 1023u) * 0.0016), HEAD, near);
    if round_head {
        // The head turns to the camera around its middle, with the stem in even parts below it.
        let middle = 1.0 - head / max(blade.height, 0.05);
        t = select(min(t * 1.4, 1.0), 1.0, from_top < 3u) * middle;
    } else if flower && (t > 0.0 || last < 6u) { t = 1.0 - 0.062 * f32(from_top); }
    let side = select(select(-1.0, 1.0, (corner & 1u) == 1u), 0.0, corner == last);

    let angle = f32(blade.turn & 255u) / 255.0 * 2.0 * PI;
    let facing = vec2f(cos(angle), sin(angle));
    let bend = f32((blade.turn >> 8u) & 255u) / 255.0;
    let width = f32((blade.turn >> 16u) & 1023u) * 0.001;
    let luck = f32(blade.turn >> 26u) / 63.0;
    let slope = unpack2x16snorm(blade.normal);
    let ground = vec3f(slope.x, sqrt(max(1.0 - dot(slope, slope), 0.01)), slope.y);
    let up = normalize(ground + vec3f(0.0, 1.0, 0.0));
    let now = curve(blade, t, facing, bend, up, g.time, luck);
    let old = curve(blade, t, facing, bend, up, g.last_time, luck);
    let root = from_eye(blade.position);
    let far = length(root);

    // Far blades turn their wide side to the camera, or most would vanish.
    let flat = vec3f(-facing.y, 0.0, facing.x);
    let view = normalize(root + vec3f(0.0, 0.2, 0.0));
    let seen_side = normalize(cross(now.along, view) + flat * 1e-3);
    let turned = seen_side * select(-1.0, 1.0, dot(seen_side, flat) >= 0.0);
    let across = normalize(mix(flat, turned, 0.35 + 0.65 * smoothstep(5.0, 22.0, far)));
    var taper = 1.0 - 0.75 * t * t;
    if flower { taper = select(0.4, 3.6, from_top == 1u); }
    var half = width * 0.5 * taper;
    if round_head { half = select(max(0.0011, width * 0.25), head, from_top == 1u); }
    let out = across * side * half;

    var seen: Seen;
    var rise = vec3f(0.0);
    if round_head && from_top < 3u {
        let to_top = cross(across, view);
        rise = normalize(now.along * 0.35 + to_top * select(-1.0, 1.0, to_top.y > 0.0)) * head * (1.0 - f32(from_top));
    }
    let away = root + now.at + out + rise;
    seen.clip = g.clip * vec4f(away, 1.0);
    seen.now = g.steady * vec4f(away, 1.0);
    seen.before = g.before * vec4f(root + old.at + out + rise, 1.0);
    let face = normalize(cross(across, now.along));
    let front = face * select(-1.0, 1.0, dot(face, view) < 0.0);
    let round = normalize(front + across * side * 0.6);
    seen.normal = normalize(mix(round, ground, 0.62 + 0.33 * smoothstep(10.0, 110.0, far)));
    let wind = gust(blade.position.xz, 0.3);
    let foot = mix(0.34, 0.75, smoothstep(20.0, 140.0, far));
    seen.color = color.rgb * color.rgb * mix(foot, 1.30, t) * (1.0 + (wind - 0.5) * 0.42);
    let bloom = unpack4x8unorm(blade.bloom).rgb;
    seen.bloom = vec4f(bloom * bloom, select(select(2.5, 1.5, near), luck, near && flower));
    if flower && !near && from_top < 2u { seen.color = seen.bloom.rgb; }
    seen.shade = vec2f(mix(0.35, 1.0, sqrt(t)), t);
    seen.head = vec2f(side, 1.0 - f32(from_top));
    if flower && from_top != 1u { seen.head.x = side * 0.0011 / HEAD; }
    return seen;
}

@fragment
fn fragment(seen: Seen) -> Written {
    var s: Surface;
    s.albedo = seen.color;
    s.normal = normalize(seen.normal);
    // The normal leans towards the ground, so that a meadow is lit evenly. Its blades still point
    // everywhere, and only a rough surface scatters the sun as they do.
    s.roughness = mix(0.84, 0.95, smoothstep(4.0, 60.0, seen.now.w));
    s.occlusion = seen.shade.x;
    if seen.bloom.a < 2.0 {
        // Lengthwise veins, and a groove in the middle.
        let x = seen.head.x;
        s.albedo *= 0.88 + 0.24 * smoothstep(0.0, 0.25, abs(x)) - 0.10 * abs(fract(x * 3.0) - 0.5);
    }
    if seen.bloom.a <= 1.0 && seen.head.y > -1.0 {
        // The head is cut into petals around a yellow middle.
        let luck = seen.bloom.a;
        let count = floor(5.0 + 9.0 * luck * luck);
        let far = length(seen.head) * 1.42;
        let part = abs(fract(atan2(seen.head.y, seen.head.x) / (2.0 * PI) * count + luck) * 2.0 - 1.0);
        let petal = far < 0.72 + 0.28 * sqrt(1.0 - part * part);
        if petal {
            let middle = 1.0 - smoothstep(0.24, 0.30, far);
            let crease = smoothstep(1.0, 0.55, part) * (1.0 - 0.18 * smoothstep(0.25, 0.0, part));
            s.albedo = mix(seen.bloom.rgb * mix(0.55, 1.08, crease) * mix(0.75, 1.05, far), vec3f(0.62, 0.36, 0.03), middle);
            s.occlusion = 1.0;
        } else if seen.head.y > 0.0 || abs(seen.head.x) > 0.0011 / HEAD { discard; }
    }
    s.transmission = 0.34;
    return write(s, moved(seen.now, seen.before));
}
