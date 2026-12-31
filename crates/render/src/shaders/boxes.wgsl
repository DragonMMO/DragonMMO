// The places of flames and smoke, one box for each.

struct Box {
    low: vec3f,
    // The page in `flame_map`, or TREE, SMOKE, JET or SOOT.
    page: u32,
    high: vec3f,
    unused: f32,
    // Land: the first square of the page as x and z, unused, and the height that others count from.
    // Trees: the foot, and the height.
    // Smoke: the middle of its foot, and the height.
    // Breath: the place of its first end in `jets`.
    // Smoke of breath: its middle, and its radius.
    a: vec4f,
    // Trees: where it caught fire, and the seconds since then.
    // Smoke: how thick it is, how wide at its foot, how much light the fire throws on it, and how white it is.
    // Smoke of breath: how thick it is, how much it glows, how much of its life is over, and how large the dragon is.
    b: vec4f,
    // How far it burns, how far it had burned before, the radius of the crown, and how pointed it is.
    // Smoke of breath: metres per second.
    c: vec4f,
    // How far it leans.
    d: vec4f,
}

// Pages in a row of `flame_map`, each with one square more on every side.
const MAP_ROW: u32 = 16u;
const MAP_SIDE: f32 = 1056.0;

/// Where a place on a page lies in `flame_map`, from 0 to 1.
fn on_map(page: u32, first: vec2f, p: vec2f) -> vec2f {
    return ((p + HALF_LAND) * 2.0 - first + 1.0 + vec2f(vec2u(page % MAP_ROW, page / MAP_ROW) * 66u)) / MAP_SIDE;
}

const TREE: u32 = 0xffffffffu;
const SMOKE: u32 = 0xfffffffeu;
const JET: u32 = 0xfffffffdu;
const SOOT: u32 = 0xfffffffcu;
