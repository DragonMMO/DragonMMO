// The colours of a dragon, made of its traits. The pictures only say where on the body something is and how the
// scales break up the light, see art/dragon/build/coat.py. All colours here are in sRGB until the end, where equal steps
// look equal.

// What `coat.rs` in the crate `looks` writes.
struct Coat {
    colors: array<vec4f, 16>,
    numbers: array<vec4f, 10>,
}

const BACK = 0u; const FLANK = 1u; const MOTTLE = 2u; const BELLY = 3u; const PATTERN = 4u; const ACCENT = 5u; const POINTS = 6u;
const MEMBRANE = 7u; const HEM = 8u; const HORN = 9u; const TIP = 10u; const CREST = 11u; const IRIS = 12u; const RIM = 13u;
const MOUTH = 14u; const CLAW = 15u;

// One more bar for each of these along the body. `Where` has it coarse in green, and exact for every two in blue and alpha.
const ALONG = 28.0;

fn from_srgb(c: vec3f) -> vec3f {
    let x = max(c, vec3f(0.0));
    return select(pow((x + 0.055) / 1.055, vec3f(2.4)), x / 12.92, x <= vec3f(0.04045));
}

// 0 is the middle of a noise, and 1 its usual swing.
fn score(x: f32) -> f32 { return (x - 0.5) * 6.0; }

// From 0 to 1 around an edge that is `wide`.
fn edge(at: f32, wide: f32, x: f32) -> f32 { return smoothstep(at - 0.5 * wide, at + 0.5 * wide, x); }

// Both noises turned into one, which lies elsewhere for each dragon.
fn laid(pair: vec2f, place: f32) -> f32 {
    let turn = vec2f(cos(place * 2.0 * PI), sin(place * 2.0 * PI));
    return dot((pair - 0.5) * 6.0, turn);
}

fn along(w: vec4f) -> f32 {
    let coarse = w.y * ALONG;
    let off = atan2(w.w * 2.0 - 1.0, w.z * 2.0 - 1.0) / PI - coarse;
    return coarse + off - 2.0 * round(0.5 * off);
}

// Skin of the body and of the head.
fn skin_color(own: u32, detail: vec4f, w: vec4f, fields: vec4f, cells: vec4f) -> vec3f {
    let c = &coats[own];
    let shade = (*c).numbers[0];
    let bars = (*c).numbers[1];
    let spots = (*c).numbers[2];
    let more = (*c).numbers[3];
    let face = (*c).numbers[4];
    let soft = shade.z;
    let low = score(fields.z);
    let high = w.x + low * 0.035;
    let plates = saturate(detail.a * 2.0 - 1.0);
    let mouth = saturate(1.0 - detail.a * 2.0);

    // Flanks with blotches, a dark back and a pale belly.
    let blotches = edge(mix(1.7, -1.5, shade.w), mix(0.25, 2.2, soft), low) * saturate(shade.w * 5.0);
    var color = mix((*c).colors[FLANK].rgb, (*c).colors[MOTTLE].rgb, blotches);
    let back = edge(mix(1.02, 0.48, shade.x), mix(0.04, 0.5, soft), high);
    color = mix(color, (*c).colors[BACK].rgb, back * 0.94);
    let under = max((1.0 - edge(mix(0.06, 0.60, shade.y), mix(0.04, 0.34, soft), high)) * 0.92, plates * saturate(shade.y * 5.0));
    color = mix(color, (*c).colors[BELLY].rgb, under);

    // Patterns. All of them can mix, and none reaches the belly.
    let s = along(w);
    let head = 1.0 - smoothstep(2.6, 3.4, s);
    let far = (s - 3.0) / 21.0;
    let fade = select(mix(1.0, 1.0 - smoothstep(0.25, 0.60, far), -more.w), mix(1.0, smoothstep(0.35, 0.72, far), more.w), more.w > 0.0);
    let where_ = edge(mix(0.90, 0.12, more.z), 0.22, high) * (1.0 - 0.8 * under) * fade * mix(1.0, 0.45, head);
    let blur = mix(0.12, 0.9, soft);
    let wave = cos(2.0 * PI * (s * bars.y + 0.26 * low + bars.w)) + 0.22 * score(fields.x);
    let bar = edge(cos(PI * bars.z), blur, wave) * bars.x;
    let q = laid(fields.xy, bars.w);
    let size = mix(1.55, 0.35, spots.y);
    let spot = edge(size, blur, q) * spots.x;
    let ring = (1.0 - smoothstep(0.55, 1.0, abs(q - size + 0.25) / mix(0.42, 0.62, spots.y))) * spots.z;
    let heart = edge(size + 0.35, 0.5, q) * spots.z * where_;
    let wide = mix(0.05, 0.34, bars.z);
    let net = (1.0 - smoothstep(wide, wide + mix(0.05, 0.25, soft), cells.x)) * spots.w;
    let lines = edge(cos(PI * bars.z), blur, cos(2.0 * PI * (high * 7.0 * sqrt(bars.y) + 0.10 * low + bars.w))) * more.x;
    color = mix(color, mix((*c).colors[MOTTLE].rgb, (*c).colors[ACCENT].rgb, 0.4), heart * 0.65);
    var much = 1.0 - (1.0 - bar) * (1.0 - spot) * (1.0 - ring) * (1.0 - net) * (1.0 - lines);
    let speck = smoothstep(1.0 - 0.42 * more.y - 0.02, 1.0 - 0.42 * more.y + 0.02, cells.y) * saturate(more.y * 4.0) * (1.0 - 0.8 * under);
    much = max(much * where_, speck * 0.85);
    color = mix(color, (*c).colors[PATTERN].rgb, much * 0.92);

    // Paws, nose and the end of the tail, then the face.
    color = mix(color, (*c).colors[POINTS].rgb, face.x * smoothstep(0.12, 0.75, fields.w + 0.05 * low) * 0.94);
    let flash = cells.z * 2.0 - 1.0;
    color = mix(color, (*c).colors[ACCENT].rgb, saturate(max(flash, 0.0) * face.y * 1.1 + max(-flash, 0.0) * face.w * 0.95));
    color = mix(color, (*c).colors[POINTS].rgb * 0.85, saturate(cells.w * face.z * 1.1));
    color = mix(color, (*c).colors[MOUTH].rgb, mouth);
    return broken(color, detail.rgb, mix((*c).numbers[7].x, 1.0, mouth));
}

// Light and dark of scales on a plain colour. The more `contrast`, the farther they are from each other.
fn broken(color: vec3f, detail: vec3f, contrast: f32) -> vec3f {
    return color * pow(max(detail * 2.0, vec3f(0.02)) / 0.86, vec3f(contrast)) * 0.86;
}

fn wing_color(own: u32, detail: vec4f, w: vec4f, fields: vec4f) -> vec3f {
    let c = &coats[own];
    let wings = (*c).numbers[5];
    let soft = (*c).numbers[0].z;
    let place = (*c).numbers[1].w;
    let back = (*c).colors[BACK].rgb;
    let flank = (*c).colors[FLANK].rgb;
    // The skin takes on its own colour between the arm and the edge.
    let q = laid(fields.xy, place);
    let start = mix(-0.6, 0.7, (*c).numbers[9].x);
    let turned = saturate(smoothstep(start, start + 1.07, w.x) + 0.09 * q);
    // On the young, light shines through all of the wing.
    let near = min(mix(back, flank, 0.7) * (1.0 + 0.22 * (*c).numbers[8].x), vec3f(1.0));
    var color = mix(near, (*c).colors[MEMBRANE].rgb, turned);
    color = mix(color, (*c).colors[HEM].rgb, wings.x * edge(mix(0.98, 0.72, wings.x), mix(0.06, 0.42, soft), w.x));
    let bands = edge(cos(PI * (*c).numbers[1].z), mix(0.15, 0.9, soft), cos(2.0 * PI * (fields.z * 6.5 * sqrt((*c).numbers[1].y) + place)) + 0.15 * q);
    color = mix(color, (*c).colors[PATTERN].rgb, bands * wings.y * 0.85);
    color = mix(color, color * 0.45, edge(0.75, mix(0.2, 1.6, soft), q) * wings.z * 0.9);
    // An eye with a dark heart, a bright ring and a dark rim.
    let d = fields.w;
    let eye = mix(mix(mix((*c).colors[PATTERN].rgb * 0.7, (*c).colors[ACCENT].rgb, edge(0.24, 0.05, d)), (*c).colors[BELLY].rgb, edge(0.50, 0.05, d)),
        (*c).colors[PATTERN].rgb * 0.8, edge(0.62, 0.05, d));
    color = mix(color, eye, wings.w * (1.0 - edge(0.80, 0.06, d)));
    color = mix(color, color * 0.42 + vec3f(0.030, 0.010, 0.007), w.w * (*c).numbers[6].x);
    color = mix(color, mix(flank, back, 0.62), w.y);
    return broken(color, detail.rgb, 1.0);
}

// Horns, spines, claws and teeth, which `Where` tells apart.
fn hard_color(own: u32, detail: vec4f, w: vec4f) -> vec3f {
    let c = &coats[own];
    let horns = (*c).numbers[6];
    let t = w.x + 0.12 * (w.w - 0.5);
    let back = (*c).colors[BACK].rgb;
    let start = mix(1.02, 0.02, horns.y);
    var horn = mix((*c).colors[HORN].rgb, (*c).colors[TIP].rgb, smoothstep(start - 0.28, start + 0.28, t));
    horn *= 1.0 - 0.75 * horns.z * w.y * smoothstep(0.0, 0.06, w.x) * sqrt(max(1.0 - w.x, 0.0));
    horn = mix(horn, mix(back, (*c).colors[FLANK].rgb, 0.4), smoothstep(0.10, 0.0, t) * 0.8);
    let crest = (*c).colors[CREST].rgb;
    let spine = mix(mix(min(back * 1.35, vec3f(1.0)), crest, smoothstep(0.08, 0.45, t)), crest * 0.62, smoothstep(0.55, 0.98, t));
    let claw = (*c).colors[CLAW].rgb * mix(1.15, 0.55, smoothstep(0.08, 0.60, t));
    let tooth = mix(vec3f(0.52, 0.40, 0.22), vec3f(0.84, 0.79, 0.65), smoothstep(0.20, 0.62, t));
    let kind = w.z * 3.0;
    let color = select(select(select(tooth, claw, kind < 2.5), spine, kind < 1.5), horn, kind < 0.5);
    return broken(color, detail.rgb, 1.0);
}

fn eye_color(own: u32, detail: vec4f, w: vec4f) -> vec3f {
    let c = &coats[own];
    let t = w.x * 1.25;
    let near = (*c).colors[IRIS].rgb;
    let rim = (*c).colors[RIM].rgb;
    var color = mix(near, rim, smoothstep(0.35, 1.0, t));
    color = mix(color, min(near * 1.18 + 0.04, vec3f(1.0)), w.z * 0.7);
    color = mix(color, rim * 0.8, smoothstep(0.97, 1.03, t));
    return broken(color, detail.rgb, 1.0) * (1.0 - w.y) + 0.004;
}
