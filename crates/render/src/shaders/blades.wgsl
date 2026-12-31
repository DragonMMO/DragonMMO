//use meadow
// Blades of grass. The card places them anew in every frame, always at the same spots.

struct Blade {
    position: vec3f,
    height: f32,
    // Which way it bends, as an angle, how far, its width in steps of 1 mm, and its luck. Each a byte
    // or two.
    turn: u32,
    // Colour, and whether it is a flower.
    color: u32,
    // Normal of the ground.
    normal: u32,
    // Colour of the flower.
    bloom: u32,
}

const CELL: f32 = 4.0;
/// Blades at the usual density. Right in front of a small dragon there are up to [`DENSE`] times as many.
const CELL_BLADES: f32 = 1536.0;
const DENSE: f32 = 4.0;
const GROUP: u32 = 64u;
const MOST_GROUPS: u32 = 16384u;
// Room for blades of four kinds, their corners, and where each kind begins. The first are close by.
const ROOM: vec4u = vec4u(32768u, 65536u, 98304u, 163840u);
const CORNERS: vec4u = vec4u(15u, 7u, 5u, 3u);
const FIRST: vec4u = vec4u(0u, 32768u, 98304u, 196608u);

/// The square of [`CELL`] metres from which grass is counted.
fn eye_square() -> vec2i { return vec2i(floor((g.eye.xz + g.focus.xz) / CELL)); }

/// Which share of the usual blades stands at a distance. The fewer there are, the wider they get.
fn kept(far: f32) -> f32 {
    return min(pow(11.0 / max(far, 1.0), 1.55), DENSE) * smoothstep(1.0, 0.7, far / g.grass_reach);
}

/// How many more blades stand at a place. Short grass is a thick mat.
fn crowd(p: vec2f) -> f32 {
    return 1.0 + 0.9 * lawn_at(p);
}
