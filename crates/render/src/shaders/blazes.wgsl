// Flames on the body of a dragon, and breath that lands on one, see `blaze.rs`.

/// How far flames reach out of a body, and a splash out of its middle, next to how wide it is.
const CLINGS: f32 = 0.85;
const SPREADS: f32 = 1.75;
/// Metres after which the noise of flames on an adult repeats.
const BODY_REPEATS: f32 = 3.6;

/// Burning oil on a piece of a body. Flames begin all around it and are swept along with the air, until they are torn into
/// tongues.
fn on_body(box: Box, p: vec3f) -> Flame {
    let ab = box.b.xyz - box.a.xyz;
    let flow = box.c.xyz;
    let large = box.c.w;
    let o = p - box.a.xyz;
    // The nearest place on the piece, and how far the flame has come from there.
    var s = 0.0;
    var u = 0.0;
    for (var i = 0; i < 3; i++) {
        s = saturate(dot(o - flow * u, ab) / max(dot(ab, ab), 1e-4));
        u = saturate(dot(o - ab * s, flow) / max(dot(flow, flow), 1e-4));
    }
    let out = max(length(o - ab * s - flow * u) - box.a.w * mix(1.0, 0.45, u), 0.0) / large;
    deep = -1.0;
    lit = 0.0;
    if out > CLINGS || u >= 1.0 { return Flame(0.0, 0.0); }
    // Longer in the way of the air, and swept along with it.
    let way = normalize(flow);
    let q = (o - way * dot(o, way) * 0.52 - box.d.xyz) / (BODY_REPEATS * large) + box.d.w * vec3f(1.0, 3.0, 7.0);
    let heat = box.b.w;
    let big = rough(q);
    // The rest can't make a flame of this.
    let most = heat * 1.10 - 0.26 - out * 1.5 - u * 0.85;
    if most + big.x * 2.0 + 0.75 < 0.0 { return Flame(0.0, 0.0); }
    let middle = rough(q * 2.0 + big.yzw * 0.22);
    var small = vec4f(0.0);
    if pixel_shows < large * 0.10 { small = rough(q * 5.0 + middle.yzw * 0.40); }
    let lumps = big.x + middle.x * 0.70 + small.x * 0.40;
    let hills = (abs(big.y) + abs(middle.y) * 0.65 + abs(small.y) * 0.45) * 2.0 - 0.40;
    var body = most + lumps * (1.35 + 0.8 * u) + hills * 0.45;
    // Tongues get thin and end before the box does.
    body -= square(smoothstep(0.55, 1.0, u)) * (0.8 + max(body, 0.0)) + smoothstep(CLINGS * 0.6, CLINGS, out) * (0.6 + max(body, 0.0));
    deep = body;
    let core = smoothstep(0.30, 0.0, out) * (1.0 - u) * heat;
    let hot_here = 0.55 + 0.26 * smoothstep(0.0, 0.8, body) + 0.20 * core + hills * 0.40 + small.w * 0.28 - 0.24 * u;
    return Flame(hot_here, smoothstep(0.0, 0.20, body) * mix(3.6, 2.2, u) / large);
}

/// Where a jet lands. It spreads into a sheet that bends back along the way of the jet, and rolls outwards all the time. Two
/// patterns take turns: each one grows from the middle, and is only seen while it is neither new nor old.
fn in_splash(box: Box, p: vec3f) -> Flame {
    let r = box.a.w;
    let q = (p - box.a.xyz) / r;
    let far = length(q);
    deep = -1.0;
    lit = 0.0;
    if far > SPREADS { return Flame(0.0, 0.0); }
    let ahead = dot(q, box.b.xyz);
    let across = length(q - box.b.xyz * ahead);
    let strong = box.b.w;
    // From the sheet. In the middle the jet still comes in.
    let sheet = ahead - 0.52 * across * across + 0.10;
    let thick = mix(0.60, 0.34, smoothstep(0.2, 1.2, across));
    let off = abs(sheet) / thick;
    let most = 0.86 * (0.45 + 0.55 * strong) - off * 0.62 - square(max(across - 0.35, 0.0)) * 0.75;
    if most < -1.1 { return Flame(0.0, 0.0); }
    var big = vec4f(0.0);
    var middle = vec4f(0.0);
    var small = vec4f(0.0);
    var all = 0.0;
    let turns = g.time * 2.6 / sqrt(box.d.z) + box.d.x;
    for (var k = 0; k < 2; k++) {
        let now = turns + 0.5 * f32(k);
        let part = fract(now);
        let much = 1.0 - abs(part * 2.0 - 1.0);
        let lucky = random3(vec3u(u32(now), u32(k) * 31u + 7u, u32(box.d.x * 65536.0)));
        let there = q / (0.50 + 1.15 * part);
        let a = rough(there * 0.34 + lucky);
        let b = rough(there * 0.80 + a.yzw * 0.40 + lucky.zxy);
        big += a * much;
        middle += b * much;
        if pixel_shows < r * 0.05 { small += rough(there * 2.0 + b.yzw * 0.55 + lucky.yzx) * much; }
        all += much * much;
    }
    // Two that are mixed would be flatter than each one.
    let sharp = inverseSqrt(all);
    big *= sharp;
    middle *= sharp;
    small *= sharp;
    let lumps = big.x + middle.x * 0.65 + small.x * 0.40;
    let hills = (abs(big.y) + abs(middle.y) * 0.65 + abs(small.y) * 0.45) * 2.0 - 0.42;
    var body = most + (lumps * 1.45 + hills * 0.75) * mix(0.55, 1.25, smoothstep(0.1, 0.9, across));
    body -= smoothstep(SPREADS * 0.62, SPREADS, far) * (1.0 + max(body, 0.0));
    deep = body;
    let core = smoothstep(0.95, 0.0, across - lumps * 0.5) * smoothstep(1.2, 0.0, off);
    let heat = 0.55 + 0.22 * smoothstep(0.0, 0.8, body) + 0.30 * core * strong + hills * 0.42 + small.w * 0.26 - 0.16 * smoothstep(0.5, 1.5, across);
    return Flame(heat * box.d.y, smoothstep(0.0, 0.20, body) * strong * 3.4 / r);
}
