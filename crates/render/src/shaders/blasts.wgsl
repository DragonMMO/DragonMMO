//use heat
//use volumes
// Balls of fire, see `balls.rs`: between the jaws, on their way with flames and a trail of smoke behind them, and where
// they burst. The rest of the fire is in `flames.wgsl`. This is apart from it, so that none of both slows the other down.

/// How deep the last place was below the surface, next to how large all of it is. Less than 0 is outside.
var<private> deep: f32;
/// How brightly the day lights smoke at the last place. Flames only shine by themselves.
var<private> lit: f32;
/// Metres that a pixel shows where the ray meets the box.
var<private> pixel_shows: f32;

fn rough(at: vec3f) -> vec4f { return textureSampleLevel(noise, smooth_repeat, at, 0.0) - 0.5; }

/// How far flames reach out of a ball, next to its radius.
const LICKS: f32 = 1.75;

/// A ball that flies. It is round in front, and behind that its flames stream back and are torn into shreds.
fn in_ball(box: Box, p: vec3f, u: vec3f, v: vec3f) -> Flame {
    let r = box.a.w;
    let off = p - box.a.xyz;
    let ahead = dot(off, box.b.xyz);
    let side = off - box.b.xyz * ahead;
    let back = max(-ahead, 0.0) / box.b.w;
    let thin = mix(1.0, 0.22, smoothstep(0.0, 0.75, back));
    let out = select(length(side) / thin, length(off), ahead > 0.0) / r;
    deep = -1.0;
    lit = 0.0;
    if out > LICKS || back > 1.0 { return Flame(0.0, 0.0); }
    // In radii, and as fast as the dragon lives. The air holds the outside back, so all of it is swept.
    let q = vec3f(-ahead - 1.25 * sqrt(dot(side, side) + 0.16 * r * r), dot(side, u), dot(side, v)) / r;
    let time = g.time / sqrt(box.d.z);
    let own = vec3f(0.0, box.d.x, box.d.x * 7.3);
    let big = rough(vec3f(q.x / 5.6 - fract(time * 1.7), q.yz / 3.9) + own);
    let middle = rough(vec3f(q.x / 2.9 - fract(time * 3.7), q.yz / 2.0) + big.yzw * 0.32 + own);
    // Nobody sees small ones from far away.
    var small = vec4f(0.0);
    if pixel_shows < r * 0.22 { small = rough(vec3f(q.x / 1.4 - fract(time * 6.1), q.yz / 0.95) + middle.yzw * 0.35 + own); }
    let lumps = big.x + middle.x * 0.65 + small.x * 0.40;
    // Round hills with sharp creases between them.
    let hills = (abs(big.y) + abs(middle.y) * 0.65 + abs(small.y) * 0.40) * 2.0 - 0.38;
    let wild = mix(0.42, 1.25, smoothstep(0.0, 0.40, back));
    var body = 0.88 - out + (lumps * 1.5 + hills * 0.55) * wild - back * 0.62 - smoothstep(0.30, 1.0, back) * (0.90 + lumps * 1.6);
    body -= smoothstep(LICKS * 0.62, LICKS, out) * (1.0 + max(body, 0.0));
    deep = body;
    let core = smoothstep(1.10, 0.0, length(off) / r - lumps * 0.70);
    let heat = 0.58 + 0.17 * smoothstep(0.0, 0.8, body) + 0.30 * core + hills * 0.36 + small.w * 0.26 - 0.30 * back;
    return Flame(heat * box.d.y, smoothstep(0.0, 0.22, body) * 3.4 / r);
}

/// How far smoke reaches out of a trail, next to its radius, and metres per second that it rises.
const DRIFTS: f32 = 1.25;
const RISES: f32 = 1.1;

/// The trail stands in the air where the ball has been. At first something still burns in it.
fn in_trail(one: End, two: End, p: vec3f) -> Flame {
    let past = dot(p - one.at, one.along);
    let t = saturate(past / max(past + dot(two.at - p, two.along), 1e-3));
    let wide = mix(one.wide, two.wide, t);
    let out = length(p - mix(one.at, two.at, t)) / wide;
    deep = 0.0;
    if out > DRIFTS { return Flame(0.0, 0.0); }
    let age = mix(one.age, two.age, t);
    let large = abs(one.size);
    let q = p - vec3f(g.wind.x * 0.6, RISES, g.wind.y * 0.6) * g.time;
    let a = rough(q / (7.3 * large));
    let b = rough((q.zyx + a.yzw * 2.4 * large) / (2.9 * large));
    let body = 0.78 - out * out * 0.80 + (a.x * 1.15 + b.x * 1.25) * (0.50 + age) - age * 0.25;
    let much = smoothstep(0.05, 0.60, body) * smoothstep(DRIFTS, 0.80, out) * mix(one.much, two.much, t);
    lit = clamp(0.62 + a.x * 1.8 + b.x * 0.6 + dot(p - mix(one.at, two.at, t), g.to_light) / wide * 0.25, 0.2, 1.3);
    // Shreds of the flames go out one after the other.
    let heat = 0.60 - age * 3.6 + (b.z + a.z) * 0.55 + min(body, 0.6) * 0.35 - out * 0.12;
    return Flame(heat, much / wide);
}

/// How far billows reach out of a burst, next to its radius.
const REACH: f32 = 1.42;

/// Where one burst. Billows roll out of a white flash and grow with it. Their outside gets dark first, so that the fire
/// shines out of the creases. What is left is black smoke that rises.
fn in_blast(box: Box, p: vec3f) -> Flame {
    let r = box.a.w;
    let q = (p - box.a.xyz) / r;
    let far = length(q);
    // Small ones are sooner over.
    let age = box.b.w / pow(box.d.z, 0.75);
    deep = -1.0;
    lit = 1.0;
    if far > REACH { return Flame(0.0, 0.0); }
    // The middle rises faster than the outside, so billows roll over.
    let roll = vec3f(0.0, age * (0.30 - 0.22 * far), 0.0) + box.d.x * vec3f(3.1, 5.7, 9.2);
    let big = rough((q - roll) * 0.40);
    // The rest can't make anything of this.
    let old = smoothstep(1.3, 4.4, age);
    let most = 0.86 - far + abs(big.y) * 1.5 + big.x * 1.3 + 0.75;
    if most < 0.0 { return Flame(0.0, 0.0); }
    let middle = rough((q - roll) * 0.93 + big.yzw * 0.55);
    let small = rough((q - roll * 1.3) * 2.1 + middle.yzw * 0.60);
    var tiny = vec4f(0.0);
    if pixel_shows < r * 0.030 { tiny = rough((q - roll * 1.7) * 4.7 + small.yzw * 0.70); }
    let lumps = big.x + middle.x * 0.62 + small.x * 0.36 + tiny.x * 0.22;
    let hills = (abs(big.y) + abs(middle.y) * 0.62 + abs(small.y) * 0.40 + abs(tiny.y) * 0.26) * 2.0 - 0.42;
    // At first it is a smooth flash.
    let rolls = mix(0.30, 1.0, smoothstep(0.0, 0.10, age));
    var body = 0.80 - far + (lumps * 1.25 + hills * 0.85) * rolls;
    // Smoke is torn and thins out.
    body -= old * (0.30 + lumps * 0.8);
    body -= smoothstep(0.92, REACH, far) * (1.0 + max(body, 0.0));
    deep = body;
    if body <= -0.25 { return Flame(0.0, 0.0); }
    // How hot it is by now, and hotter inside. The tops of the billows cool down first.
    let cools = smoothstep(0.03, 0.50, age);
    let quick = 1.0 + box.d.w;
    let heat = 0.56 + 0.44 * exp(-3.6 * age * quick) - 0.40 * smoothstep(0.45, 1.9, age * quick)
        + 0.30 * smoothstep(0.02, 0.80, body) - hills * mix(0.16, 0.46, cools) + (small.w * 0.24 + tiny.w * 0.14) * mix(1.0, 0.5, cools);
    let edge = mix(smoothstep(0.0, 0.14, body), smoothstep(-0.10, 0.45, body), smoothstep(0.35, 1.6, age));
    if age > 0.10 {
        // Where it gets thicker towards the light, it stands in its own shadow.
        let c = rough((q - roll + g.to_light * 0.38) * 0.40);
        lit = clamp(0.44 + (big.x - c.x) * 4.4 + (hills + lumps) * 0.75 + dot(q, g.to_light) * 0.45, 0.06, 1.7);
    }
    return Flame(heat, edge * box.d.y / r);
}

//use blazes

const STEPS: i32 = 64;

@fragment
fn fragment(seen: Seen) -> Drawn {
    let box = boxes[seen.which];
    var ray = ray_into(seen.clip, box);
    if ray.end <= ray.begin { discard; }
    let ball = box.page == BALL;
    let trail = box.page == TRAIL;
    let on_dragon = box.page == BODY;
    let splash = box.page == SPLASH;
    let burst = box.page == BLAST;
    var one: End;
    var two: End;
    // The sides of a ball that flies.
    var u = vec3f(1.0, 0.0, 0.0);
    var v = vec3f(0.0, 0.0, 1.0);
    var step = box.a.w;
    if ball {
        one.at = box.a.xyz - box.b.xyz * box.b.w;
        one.along = box.b.xyz;
        two.at = box.a.xyz;
        two.along = box.b.xyz;
        two.size = -1.0;
        ray = in_piece(ray, one, two, box.a.w * LICKS);
        u = normalize(cross(box.b.xyz, select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(box.b.y) > 0.9)));
        v = cross(box.b.xyz, u);
        step = max(box.a.w * 0.17, ray.begin * 0.004);
    } else if trail {
        one = jets[u32(box.a.x)];
        two = jets[u32(box.a.x) + 1u];
        let wide = max(one.wide, two.wide);
        ray = in_piece(ray, one, two, wide * DRIFTS);
        step = max(wide * 0.40, ray.begin * 0.02);
    } else if on_dragon {
        ray = in_round(ray, (box.low + box.high) * 0.5, length(box.high - box.low) * 0.5);
        step = max(box.c.w * 0.11, ray.begin * 0.004);
    } else if splash {
        ray = in_round(ray, box.a.xyz, box.a.w * SPREADS);
        step = max(box.a.w * 0.085, ray.begin * 0.005);
    } else {
        ray = in_round(ray, box.a.xyz, box.a.w * REACH);
        step = max(box.a.w * mix(0.075, 0.15, smoothstep(0.5, 2.0, box.b.w)), ray.begin * 0.005);
    }
    if ray.end <= ray.begin { discard; }
    pixel_shows = ray.begin * f32(g.fire_step) / g.focal;
    step *= g.coarse;
    // Whole steps between both ends, or the place of the last one would show as a pattern.
    step = (ray.end - ray.begin) / clamp(ceil((ray.end - ray.begin) / step), 1.0, f32(STEPS));
    // Light of the day on smoke. Only fire is too bright for eyes in the dark.
    let sky = ambient_on(vec3f(0.0, 1.0, 0.0)) / PI;
    let white = f32(burst) * box.d.w;
    let day = mix(sky * 0.052 + g.light * 0.0110, (sky * 0.50 + g.light * 0.055) * 0.62, white * smoothstep(0.05, 0.5, box.b.w)) / dazzled(exposure.x);
    // The fire inside still shines through young smoke.
    let inside = vec3f(1.0, 0.27, 0.05) * select(0.0, 0.40 * exp(-2.0 * box.b.w), burst);
    let around = seen.around * mix(0.055, 0.22, white) / (4.0 * PI);
    var t = ray.begin + step * grain(floor(seen.clip.xy));
    var light = vec3f(0.0);
    var left = 1.0;
    var mean = 0.0;
    for (var i = 0; i < STEPS * 2 && t < ray.end && left > 0.02; i++) {
        let p = g.eye + ray.way * t;
        var flame: Flame;
        var stride = step;
        if ball { flame = in_ball(box, p, u, v); } else if trail { flame = in_trail(one, two, p); } else if on_dragon { flame = on_body(box, p); } else if splash { flame = in_splash(box, p); } else { flame = in_blast(box, p); }
        // Their surface needs the closest look.
        if !trail { stride *= mix(0.50, 1.7, smoothstep(0.05, 0.60, abs(deep - 0.08))); }
        if flame.thick > 0.001 {
            let gone = left * (1.0 - exp(-flame.thick * stride));
            light += gone * (day * lit + inside + around + hot(flame.heat));
            mean += gone * t;
            left -= gone;
        }
        t += stride;
    }
    let covers = 1.0 - left;
    if covers < 0.002 { discard; }
    var pace = box.c.xyz;
    if trail { pace = vec3f(g.wind.x * 0.6, RISES, g.wind.y * 0.6); } else if splash {
        pace += (g.eye + ray.way * mean / covers - box.a.xyz) * 1.5;
    } else if on_dragon {
        pace = box.e.xyz + normalize(box.c.xyz) * min(4.0 + 0.35 * length(box.e.xyz), 13.0) * sqrt(box.c.w);
    } else if burst {
        // It grows, and rises.
        let there = g.eye + ray.way * mean / covers;
        pace = (there - box.a.xyz) * box.grows + vec3f(g.wind.x * 0.6, 2.0, g.wind.y * 0.6) * saturate(box.b.w);
    }
    // What stands behind thin smoke would blur if it moved with it.
    return drawn(ray, light, left, mean, pace, smoothstep(0.25, 0.85, covers));
}
