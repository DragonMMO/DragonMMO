// The places of flames and smoke, one box for each.

struct Box {
    low: vec3f,
    // The page in `flame_map`, or TREE or SMOKE.
    page: u32,
    high: vec3f,
    unused: f32,
    // Land: the first square of the page as x and z, unused, and the height that others count from.
    // Trees: the foot, and the height.
    // Smoke: the middle of its foot, and the height.
    a: vec4f,
    // Trees: where it caught fire, and the seconds since then.
    // Smoke: how thick it is, how wide at its foot, how much light the fire throws on it, and how white it is.
    b: vec4f,
    // How far it burns, how far it had burned before, the radius of the crown, and how pointed it is.
    c: vec4f,
    // How far it leans.
    d: vec4f,
}

const TREE: u32 = 0xffffffffu;
const SMOKE: u32 = 0xfffffffeu;
