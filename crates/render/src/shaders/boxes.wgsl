// The places of flames and smoke, one box for each.

struct Box {
    low: vec3f,
    // The page in `flame_map`, or TREE, SMOKE, JET, SOOT, BALL, TRAIL, BLAST, BODY or SPLASH.
    page: u32,
    high: vec3f,
    // Where a ball burst: how fast that grows, next to how large it is, per second.
    grows: f32,
    // Land: the first square of the page as x and z, unused, and the height that others count from.
    // Trees: the foot, and the height.
    // Smoke: the middle of its foot, and the height.
    // Breath: the place of its first end in `jets`.
    // Smoke of breath: its middle, and its radius.
    // Balls of fire: the same. Their trails are like breath.
    // Flames on a body: one end of that piece, and its radius. Breath that lands on one: its middle, and its radius.
    a: vec4f,
    // Trees: where it caught fire, and the seconds since then.
    // Smoke: how thick it is, how wide at its foot, how much light the fire throws on it, and how white it is.
    // Smoke of breath: how thick it is, how much it glows, how much of its life is over, and how large the dragon is.
    // Balls of fire: the way that they fly, and metres of flames behind them. Where one burst: that place, and seconds since then.
    // Flames on a body: its other end, and how hot it is. Breath that lands on one: the way of the jet, and how much lands.
    b: vec4f,
    // How far it burns, how far it had burned before, the radius of the crown, and how pointed it is.
    // Smoke of breath: metres per second.
    // Balls of fire: the same, and seconds since they left the jaws, also for one that burst.
    // Flames on a body: how far they reach with the air, and how large the dragon is.
    // Breath that lands on one: metres per second of that one, and how old the fire is.
    c: vec4f,
    // How far it leans.
    // Balls of fire: a number of their own from 0 to 1, how bright they are, how large the dragon is, and whether they are
    // still between its jaws. Where one burst: the same number, how thick it is, how large, and how white its smoke is.
    // Flames on a body: metres that they have moved, and a number of their own from 0 to 1.
    // Breath that lands on one: the same number, how bright it is, and how large the dragon is that breathes.
    d: vec4f,
    // Flames on a body: metres per second of the dragon, and how many embers fly from here, from 0 to 1.
    e: vec4f,
}

// Pages in a row of `flame_map`, each with one square more on every side.
const MAP_ROW: u32 = 16u;
const MAP_SIDE: f32 = 1056.0;

/// Where a place on a page lies in `flame_map`, from 0 to 1.
fn on_map(page: u32, first: vec2f, p: vec2f) -> vec2f {
    return (burn_square(p) - first + 1.0 + vec2f(vec2u(page % MAP_ROW, page / MAP_ROW) * 66u)) / MAP_SIDE;
}

const TREE: u32 = 0xffffffffu;
const SMOKE: u32 = 0xfffffffeu;
const JET: u32 = 0xfffffffdu;
const SOOT: u32 = 0xfffffffcu;
const BALL: u32 = 0xfffffffbu;
const TRAIL: u32 = 0xfffffffau;
const BLAST: u32 = 0xfffffff9u;
const BODY: u32 = 0xfffffff8u;
const SPLASH: u32 = 0xfffffff7u;
