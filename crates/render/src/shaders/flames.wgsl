//use burnt
//use heat
//use air
//use boxes
// Flames on land and in trees that burn and the smoke above, at half the size of the picture. Each box
// holds the flames of 4 m of land or of one tree, or a column of smoke, so only what burns costs anything.

@group(1) @binding(0) var<storage, read> boxes: array<Box>;
@group(1) @binding(1) var flame_map: texture_2d<f32>;
@group(1) @binding(2) var noise: texture_3d<f32>;
@group(1) @binding(3) var depth_map: texture_depth_2d;
@group(1) @binding(4) var air: texture_3d<f32>;
@group(1) @binding(5) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(6) var<storage, read> exposure: vec4f;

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
    let at = ((p.xz + HALF_LAND) * 2.0 - box.a.xy + 1.0 + vec2f(vec2u(box.page % 8u, box.page / 8u) * 66u)) / 528.0;
    let here = textureSampleLevel(flame_map, smooth_clamp, at, 0.0);
    let above = p.y - box.a.w - here.x;
    if here.y < 0.02 || above > here.y * 1.7 || above < -0.3 { return Flame(0.0, 0.0); }
    let up = max(above, 0.0) / here.y;
    let n = curls(p);
    // Whole at the ground, and torn into tongues above.
    let body = 0.62 - 0.90 * up + n.x * 1.6 * (0.45 + min(up, 0.9)) + n.y * 1.9 * (0.35 + min(up, 0.9)) - square(smoothstep(0.7, 1.7, up)) * 1.6;
    return Flame(0.60 + 0.34 * body + 0.10 * here.z - 0.08 * up, sheets(body, n) * smoothstep(0.0, 0.35, here.y) * 2.6);
}

fn in_tree(box: Box, p: vec3f) -> Flame {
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
    let begin = max(max(low.x, max(low.y, low.z)), 0.15);
    let end = min(min(high.x, min(high.y, high.z)), select(length(behind), 1e6, depth == 0.0));
    if end <= begin { discard; }
    let tree = box.page == TREE;
    let smoke = box.page == SMOKE;
    var step = max(select(0.10, 0.20, tree), begin * 0.007);
    if smoke { step = max(0.7, begin * 0.02); }
    // Whole steps between both ends, or the place of the last one would show as a pattern.
    step = (end - begin) / clamp(ceil((end - begin) / step), 1.0, select(f32(STEPS), 40.0, smoke));
    // Light on smoke: of the sky, the sun, and the fire below.
    let day = (ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.8 + g.light * 0.10) * mix(vec3f(0.27, 0.255, 0.245), vec3f(0.62, 0.62, 0.63), box.b.w)
        // Only fire is too bright for eyes in the dark.
        / dazzled(exposure.x);
    let below = vec3f(1.0, 0.34, 0.09) * box.b.z;
    var t = begin + step * grain(vec2f(pixel));
    var light = vec3f(0.0);
    var left = 1.0;
    var mean = 0.0;
    for (var i = 0; i < STEPS && t < end && left > 0.02; i++) {
        let p = g.eye + way * t;
        var flame: Flame;
        if tree { flame = in_tree(box, p); } else if smoke { flame = in_smoke(box, p); } else { flame = on_land(box, p); }
        if flame.thick > 0.001 {
            let gone = 1.0 - exp(-flame.thick * step);
            if smoke { light += left * gone * (day * flame.heat + below * exp(-(p.y - box.a.y) * 0.22)); } else { light += left * gone * hot(flame.heat); }
            let hides = gone * select(0.45, 1.0, smoke);
            mean += left * hides * t;
            left *= 1.0 - hides;
        }
        t += step;
    }
    let covers = 1.0 - left;
    if covers < 0.002 { discard; }
    let now = way * mean / covers;
    let rose = select(vec3f(0.0, RISES, 0.0), vec3f(g.wind.x * 0.6, SMOKE_RISES, g.wind.y * 0.6), smoke) * (g.time - g.last_time);
    let motion = moved(g.steady * vec4f(now, 1.0), g.before * vec4f(now - rose, 1.0));
    // What stands behind thin smoke would blur if it moved with it.
    return Drawn(vec4f(light, covers), vec4f(motion * covers, mean, covers) * select(1.0, 0.12, smoke));
}
