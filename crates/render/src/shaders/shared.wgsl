// What every pass can read: numbers of this frame, samplers, and textures that never change.

struct Globals {
    // From metres relative to the eye to the screen. Depth is 1 at the near plane and 0 far away.
    clip: mat4x4f,
    unclip: mat4x4f,
    // The same without the small shifts for anti-aliasing: now, and in the last frame. Both take
    // metres relative to the eye of this frame.
    steady: mat4x4f,
    before: mat4x4f,
    // The eye in the world is the sum of both, which keeps large worlds precise.
    eye_cell: vec3f,
    time: f32,
    eye_rest: vec3f,
    last_time: f32,
    eye: vec3f,
    frame: u32,
    // Pixels that are drawn, and pixels on the screen.
    size: vec2f,
    output: vec2f,
    jitter: vec2f,
    // Pixels that something 1 m large covers from 1 m away.
    focal: f32,
    near: f32,
    to_sun: vec3f,
    haze: f32,
    to_moon: vec3f,
    mist: f32,
    // The brighter one of sun and moon, and its light at the eye.
    to_light: vec3f,
    cloud_base: f32,
    light: vec3f,
    cloud_cover: f32,
    // Metres per second to the east and south.
    wind: vec2f,
    // How far the clouds have drifted.
    drift: vec2f,
    shadow_clip: array<mat4x4f, 4>,
    // Metres of a shadow texel.
    shadow_texel: vec4f,
    // Metres of depth in each shadow map.
    shadow_depth: vec4f,
    // The corner of the patch map, as x and z, its metres, and unused.
    patch_area: vec4f,
    // Metres from the camera where each sheet of the land but the last begins to blend into the next, and where it ends.
    land_begin: vec4f,
    land_end: vec4f,
    // Where the grass is short: the middle as x and z, and the metres where that begins to end and ends.
    lawn: vec4f,
    shadow_size: f32,
    grass_reach: f32,
    // Metres that the eye is under water, or 0.
    under: f32,
    // The scale that is drawn, divided by the one that detail has followed it to. Not 1 for a moment
    // after a change.
    ahead: f32,
    // Metres from the eye to where detail is chosen from. Always 0 but in the test for pop-in.
    focus: vec3f,
    // The time in beats as `burn_marks` count them, or less than 0 if nothing ever burned.
    burn_time: f32,
    // Metres from the camera in which large trees and rocks are on the card.
    trees: f32,
    // Drawn pixels for each pixel of the flames, along each side: 1, or 2 while there are many.
    fire_step: u32,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var smooth_repeat: sampler;
@group(0) @binding(2) var smooth_clamp: sampler;
@group(0) @binding(3) var sharp_clamp: sampler;
@group(0) @binding(4) var fine_repeat: sampler;
@group(0) @binding(5) var compare: sampler_comparison;
// The land around the camera on five sheets, see `mosaic.rs`. Only the functions about the land below read them.
// Its height in metres.
@group(0) @binding(6) var land_height: texture_2d_array<f32>;
// x and z of its normal.
@group(0) @binding(7) var land_normal: texture_2d_array<f32>;
// What it is made of, on two layers for each sheet.
@group(0) @binding(8) var land_ground: texture_2d_array<f32>;
// How much leaves cover the sky, how high they are, how red the rock is, and whether it is a hollow.
@group(0) @binding(9) var land_canopy: texture_2d_array<f32>;
@group(0) @binding(10) var ground_color: texture_2d_array<f32>;
@group(0) @binding(11) var ground_shape: texture_2d_array<f32>;
// Tops of the rock blocks, which plants grow on as well.
@group(0) @binding(12) var patch_height: texture_2d<f32>;
@group(0) @binding(13) var<storage, read> materials: array<Material>;
// Four different smooth noises that repeat.
@group(0) @binding(14) var noise_map: texture_2d<f32>;
// What burned, see `burnt.wgsl`. The place of each page of the map in `burn_marks`, counted from 1.
@group(0) @binding(15) var burn_pages: texture_2d<u32>;
// When each square of a page caught fire, with one more square on each side.
@group(0) @binding(16) var burn_marks: texture_2d<u32>;
// For each tree and rock its place in `burnt_trees`, counted from 1.
@group(0) @binding(17) var<storage, read> tree_places: array<u32>;
@group(0) @binding(18) var<storage, read> burnt_trees: array<BurntTree>;

struct BurntTree {
    // Where in the world it caught fire, and when in beats, or less than 0 if it is cold.
    at: vec3f,
    lit: f32,
    // Metres from there that burn, and that had burned before.
    reach: f32,
    gone: f32,
    unused: vec2f,
}

struct Material {
    tint: vec3f,
    roughness: f32,
    // Places in `pictures`, or NONE.
    color: u32,
    normal: u32,
    surface: u32,
    // Light that shines through, from 0 to 1. More than 0 only for leaves.
    transmission: f32,
    // Part of the picture that belongs to the foot of a trunk, and shows only there.
    foot: f32,
    // How much of the colour of the ground the green of small plants takes.
    ground: f32,
}

const NONE: u32 = 0xffffffffu;
const PI: f32 = 3.14159265;
// The world reaches from minus this to this, in metres.
const HALF_WORLD: f32 = 16384.0;
// Points in a row of a sheet of the land.
const SHEET: f32 = 2048.0;
const LAST_SHEET: f32 = 4.0;

fn square(x: f32) -> f32 { return x * x; }

/// Metres from the eye to a point of the world.
fn from_eye(p: vec3f) -> vec3f {
    return (p - g.eye_cell) - g.eye_rest;
}

/// Metres that decide how much detail something gets.
fn detail_far(away: vec3f) -> f32 {
    return length(away - g.focus);
}

/// How much is left of things that thin out, so that nothing ends where `reach` does.
fn thinned(far: f32, reach: f32) -> f32 { return saturate((reach - far) / (0.15 * reach)); }

/// Where a pixel looks, not normalised. `uv` is 0 to 1 from the top left.
fn away(uv: vec2f, depth: f32) -> vec3f {
    let p = g.unclip * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    return p.xyz / p.w;
}

/// Pixels per screen that a point moved since the last frame, as a share of the screen.
fn moved(now: vec4f, before: vec4f) -> vec2f {
    return (now.xy / now.w - before.xy / before.w) * vec2f(0.5, -0.5);
}

/// Farther than this, the map of the woods throws the shadows of trees, and not they themselves. Less
/// if the sun is so low that each ray meets many trees, and so weak that nobody sees the difference.
fn shadow_reach() -> f32 {
    return mix(90.0, 260.0, smoothstep(0.02, 0.13, g.to_light.y));
}

/// How much finer textures are read than the drawn pixels need. Anti-aliasing puts pixels of the
/// screen together from many frames, so it can show that.
fn finer() -> f32 {
    return 0.7 * g.size.y / g.output.y;
}

// The land. All that shaders know about it comes through these functions. A level says how fine it has to be: 0 is
// one metre, and each more is twice that.

/// Whether a place is in the world, and at least so many metres from its edge.
fn land_has(p: vec2f, inside: f32) -> bool {
    return all(abs(p) <= vec2f(HALF_WORLD - inside));
}

/// The sheet to read at a place. Between two whole numbers it is a part of both. It is the one that is wanted, or the
/// finest one that reaches there.
fn land_sheet(p: vec2f, wanted: f32) -> f32 {
    let off = abs(p - g.eye.xz - g.focus.xz);
    let past = saturate((max(off.x, off.y) - g.land_begin) / (g.land_end - g.land_begin));
    return min(max(wanted, dot(past, vec4f(1.0))), LAST_SHEET);
}

/// Where a place is on a sheet. The same place is always at the same one, and the sheet repeats.
fn on_sheet(p: vec2f, sheet: i32) -> vec2f {
    return p / (SHEET * f32(1u << u32(sheet)));
}

fn height_on(p: vec2f, sheet: i32) -> f32 {
    return textureSampleLevel(land_height, smooth_repeat, on_sheet(p, sheet) + 0.5 / SHEET, sheet, 0.0).r;
}

fn height_between(p: vec2f, sheet: f32) -> f32 {
    let i = i32(sheet);
    let height = height_on(p, i);
    if fract(sheet) == 0.0 { return height; }
    return mix(height, height_on(p, i + 1), fract(sheet));
}

/// The height of the bare ground.
fn land_at(p: vec2f) -> f32 { return height_between(p, land_sheet(p, 0.0)); }

/// The same for places that don't need the finest sheet.
fn land_near(p: vec2f, level: f32) -> f32 { return height_between(p, land_sheet(p, floor(level))); }

/// The mean height around a place, over about 2^level metres. Sheets have the height of single points, so this takes
/// the mean of four.
fn land_smooth(p: vec2f, level: f32) -> f32 {
    let sheet = land_sheet(p, floor(level - 1.0));
    let o = vec2f(0.45, -0.45) * exp2(level);
    return 0.25 * (height_between(p + o.xx, sheet) + height_between(p + o.xy, sheet) + height_between(p + o.yx, sheet) + height_between(p + o.yy, sheet));
}

/// x and z of its normal.
fn land_slope(p: vec2f, level: f32) -> vec2f {
    let sheet = land_sheet(p, level);
    let i = i32(sheet);
    let slope = textureSampleLevel(land_normal, smooth_repeat, on_sheet(p, i), i, 0.0).xy;
    if fract(sheet) == 0.0 { return slope; }
    return mix(slope, textureSampleLevel(land_normal, smooth_repeat, on_sheet(p, i + 1), i + 1, 0.0).xy, fract(sheet));
}

/// The shares of what the ground is made of: the first four, or the last four.
fn land_shares(p: vec2f, half: i32, level: f32) -> vec4f {
    // Its squares are twice as large as the metres between heights.
    let sheet = land_sheet(p, level - 1.0);
    let i = i32(sheet);
    let shares = textureSampleLevel(land_ground, smooth_repeat, on_sheet(p, i), i * 2 + half, 0.0);
    if fract(sheet) == 0.0 { return shares; }
    return mix(shares, textureSampleLevel(land_ground, smooth_repeat, on_sheet(p, i + 1), i * 2 + 2 + half, 0.0), fract(sheet));
}

/// A place in squares of half a metre from the corner of the map, as `world::burns` counts them.
fn burn_square(p: vec2f) -> vec2f { return (p + HALF_WORLD) * 2.0; }

struct Woods {
    // How much leaves cover the sky, and up to how many metres above the ground.
    cover: f32,
    high: f32,
    // How red the rock is, and whether it is a hollow, where 0.5 is even.
    warm: f32,
    hollow: f32,
}

fn land_woods(p: vec2f, level: f32) -> Woods {
    // And these are four times as large.
    let sheet = land_sheet(p, level - 2.0);
    let i = i32(sheet);
    var woods = textureSampleLevel(land_canopy, smooth_repeat, on_sheet(p, i), i, 0.0);
    if fract(sheet) > 0.0 {
        woods = mix(woods, textureSampleLevel(land_canopy, smooth_repeat, on_sheet(p, i + 1), i + 1, 0.0), fract(sheet));
    }
    return Woods(woods.r, woods.g * 64.0, woods.b, woods.a);
}

/// How much leaves there are above a point, which is so high above the ground.
fn leaves_above(woods: Woods, above: f32) -> f32 {
    return woods.cover * saturate(1.0 - above / max(woods.high, 1.0));
}

/// The turf on top of the rock blocks: -100 where there is none, and -1000 on their walls.
fn turf_at(p: vec2f) -> f32 {
    let on = (p - g.patch_area.xy) / g.patch_area.z;
    if any(on <= vec2f(0.0)) || any(on >= vec2f(1.0)) { return -100.0; }
    return textureSampleLevel(patch_height, sharp_clamp, on, 0.0).r;
}

fn pack_direction(n: vec3f) -> vec2f {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    let folded = (1.0 - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
    return select(folded, p, n.z >= 0.0);
}

fn unpack_direction(e: vec2f) -> vec3f {
    let z = 1.0 - abs(e.x) - abs(e.y);
    let folded = (1.0 - abs(e.yx)) * select(vec2f(-1.0), vec2f(1.0), e >= vec2f(0.0));
    return normalize(vec3f(select(folded, e, z >= 0.0), z));
}

fn hash_bits(x: vec3u) -> vec3u {
    var v = x * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3u(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

fn random3(x: vec3u) -> vec3f {
    return vec3f(hash_bits(x) >> vec3u(8u)) / 16777216.0;
}

/// Even noise in the picture that changes with every frame, for spreading samples.
fn grain(pixel: vec2f) -> f32 {
    let still = fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
    // Steps of the golden ratio fill the range evenly after any number of frames.
    return fract(still + 0.61803399 * f32(g.frame % 1024u));
}

/// The pixel of each four that is drawn in this frame, where a picture has half the size.
fn drawn_corner() -> vec2u {
    let i = g.frame & 3u;
    return vec2u((i & 1u) ^ (i >> 1u), i & 1u);
}

/// The same for flames.
fn fire_pixel(pixel: vec2u) -> vec2u {
    return min(pixel * g.fire_step + drawn_corner() * (g.fire_step - 1u), vec2u(g.size) - 1u);
}

/// Smooth noise from 0 to 1.
fn value_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec3u(bitcast<vec2u>(vec2i(i)), 7u);
    let a = random3(c).x;
    let b = random3(c + vec3u(1u, 0u, 0u)).x;
    let d = random3(c + vec3u(0u, 1u, 0u)).x;
    let e = random3(c + vec3u(1u, 1u, 0u)).x;
    return mix(mix(a, b, u.x), mix(d, e, u.x), u.y);
}

/// Four smooth noises from 0 to 1 that repeat after `metres`. A pixel covers `foot` metres.
fn noises(p: vec2f, metres: f32, foot: f32) -> vec4f {
    return textureSampleLevel(noise_map, smooth_repeat, p / metres, log2(max(foot * 256.0 / metres, 1.0)));
}

/// How the colour of grass and leaves changes over the land: from fresh to dry.
fn dryness(p: vec2f) -> f32 {
    return saturate(noises(p, 530.0, 1.0).r * 0.65 + noises(p, 83.0, 0.5).g * 0.35);
}

/// What is left of a colour behind that much water, and the light in the water itself.
fn through_water(color: vec3f, far: f32) -> vec3f {
    let left = exp(-vec3f(0.36, 0.072, 0.050) * far);
    let day = g.light * (0.25 + 0.75 * max(g.to_light.y, 0.0)) * exp(-0.06 * g.under);
    return color * left + vec3f(0.004, 0.030, 0.038) * day * (1.0 - exp(-0.09 * far));
}

/// 1 where the grass is short.
fn lawn_at(p: vec2f) -> f32 {
    return 1.0 - smoothstep(g.lawn.z, g.lawn.w, distance(p, g.lawn.xy));
}

fn brightness(c: vec3f) -> f32 {
    return dot(c, vec3f(0.2126, 0.7152, 0.0722));
}

/// How far the slices of haze go at a place on the screen, in metres. From high up the last one ends
/// at the sea, because mist lies there in a thin layer that would fall between two of them.
fn haze_reach(uv: vec2f) -> f32 {
    let up = normalize(away(uv, 0.5)).y;
    let down = max((sqrt(up * up + 0.00015) - up) * 0.5, 1e-5);
    let sea = max(g.eye.y, 250.0) / down / 40000.0;
    return 40000.0 * sea / pow(1.0 + sea * sea * sea * sea, 0.25);
}
