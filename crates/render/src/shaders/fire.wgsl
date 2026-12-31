//use shared
// Fire: a block of cells around the breath of a dragon, in which gas moves and burns. The numbers here
// belong to an adult. For smaller dragons, metres and seconds inside the block shrink with them.

struct Fire {
    // From metres in the block to the world.
    to_world: mat4x4f,
    // From metres in the block to metres in the block of the last step, which may have been elsewhere.
    to_old: mat4x4f,
    // Turns directions of the last block into this one, and of this one into the world.
    turn_old: mat4x4f,
    turn: mat4x4f,
    cells: vec3f,
    // Metres of a cell.
    cell: f32,
    // The eye and the mouth in the block.
    eye: vec3f,
    // Metres in the world of a metre in the block.
    scale: f32,
    mouth: vec3f,
    // Seconds of this step.
    dt: f32,
    // Corner of the map of the ground as x and z, its side, and 1 in the cave.
    relief: vec4f,
    time: f32,
    // Seconds since the last step, for frames in between.
    late: f32,
    // Seconds between this frame and the one before it.
    passed: f32,
    // 1 if nothing of the last step counts.
    fresh: f32,
    // How many of `solids` there are.
    solid_count: u32,
    // 1 if the dragon stands, and less the faster it is.
    still: f32,
    // The pixel of each four that is drawn in this frame.
    corner: vec2u,
    // Where the jet goes when it leaves the mouth, and from where to where it is, in metres from there.
    ahead: vec3f,
    unused: f32,
    stream: vec2f,
    unused2: vec2f,
    // Trunks and bodies: two ends, and the radius with each.
    solids: array<array<vec4f, 2>, 24>,
}

/// Burning liquid, which carries the fire along.
struct Drop {
    at: vec3f,
    radius: f32,
    velocity: vec3f,
    fuel: f32,
    heat: f32,
    soot: f32,
    unused: vec2f,
}

@group(1) @binding(0) var<uniform> fire: Fire;
// Sorted along the block, and for each slice of it the first and the last one that reach it.
@group(1) @binding(1) var<storage, read> drops: array<Drop>;
@group(1) @binding(2) var<storage, read> slices: array<vec2u>;

/// The middle of a cell in metres.
fn middle(id: vec3u) -> vec3f { return (vec3f(id) + 0.5) * fire.cell; }

/// A place in the block from 0 to 1.
fn part(p: vec3f) -> vec3f { return p / (fire.cells * fire.cell); }

fn in_world(p: vec3f) -> vec3f { return (fire.to_world * vec4f(p, 1.0)).xyz; }

/// Light of hot soot. 0 to 1 is about 650 to 2000 K. Only three waves of it, as red, green and blue.
fn hot(heat: f32) -> vec3f {
    let kelvin = 650.0 + 1350.0 * clamp(heat, 0.0, 1.2);
    let wave = vec3f(0.612, 0.549, 0.465);
    let light = FLAME * vec3f(1.0, 0.62, 0.46) * pow(wave, vec3f(-5.0)) / (exp(vec3f(14388.0) / (wave * kelvin)) - 1.0);
    // The hottest parts look almost white, as on film.
    return mix(light, light.r * vec3f(0.95, 0.66, 0.40), 0.15 * smoothstep(0.75, 1.15, heat));
}

// How bright flames are, next to things in the sun.
const FLAME: f32 = 2.6e5;
// How much light soot stops per metre.
const THICK: f32 = 1.5;
