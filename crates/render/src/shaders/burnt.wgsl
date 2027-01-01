//use shared
// What has burned: squares of land, and trees. Each one only says when it caught fire, and everything
// else follows from that here. See `world::burns`.

const BEAT: f32 = 8.0 / 60.0;
const LONG_AGO: f32 = 1e4;
// Metres in a second that fire goes through a crown. `shader.rs` puts in the one of `world::burns`.
const PACE: f32 = 2.6;

struct Fired {
    burned: bool,
    // Whether it had burned before.
    again: bool,
    // Seconds since it caught fire.
    age: f32,
    // From 0 to 1.
    heat: f32,
}

fn seconds_since(beat: f32) -> f32 {
    var beats = g.burn_time - beat;
    // Beats begin again from time to time. What is lit in a moment counts as lit now.
    if beats < -2.0 { beats += 4094.0; }
    return select(max(beats, 0.0), 0.0, beats > 4090.0) * BEAT;
}

fn fired(mark: u32) -> Fired {
    let beat = mark & 4095u;
    if beat == 0u { return Fired(false, false, 0.0, 0.0); }
    let age = select(seconds_since(f32(beat)), LONG_AGO, beat == 4095u);
    return Fired(true, (mark >> 15u) == 1u, age, f32((mark >> 12u) & 7u) / 7.0);
}

/// Seconds that a square has flames.
fn flame_seconds(heat: f32) -> f32 { return 1.0 + 3.85 * heat; }

/// Where the mark of a square lies, or -1 if nothing burned around it.
fn mark_place(square: vec2i) -> vec2i {
    let page = square >> vec2u(6u);
    if any(page < vec2i(0)) || any(page > vec2i(1023)) { return vec2i(-1); }
    let slot = i32(textureLoad(burn_pages, page, 0).r) - 1;
    if slot < 0 { return vec2i(-1); }
    return vec2i(slot % 32, slot / 32) * 66 + 1 + (square & vec2i(63));
}

/// Fire never leaves the edges of squares behind.
fn ragged(p: vec2f) -> vec2f {
    return p + (noises(p, 13.7, 0.0).rg - 0.5) * 2.6 + (noises(p.yx, 3.1, 0.0).ba - 0.5) * 1.3;
}

/// How much of a square turned black. Where the fire was weak, it only singed.
fn blackened(one: Fired) -> f32 { return smoothstep(0.0, 0.6, one.heat); }

/// The square that a place belongs to.
fn fired_at(p: vec2f) -> Fired {
    if g.burn_time < 0.0 { return Fired(false, false, 0.0, 0.0); }
    let at = mark_place(vec2i(floor(burn_square(ragged(p)))));
    if at.x < 0 { return Fired(false, false, 0.0, 0.0); }
    return fired(textureLoad(burn_marks, at, 0).r);
}

struct Burnt {
    // Both from 0 to 1: how much of it burned, and how much still glows.
    black: f32,
    glow: f32,
}

/// The same with soft edges. A pixel covers `foot` metres.
fn burnt_at(p: vec2f, foot: f32) -> Burnt {
    var burnt = Burnt(0.0, 0.0);
    if g.burn_time < 0.0 { return burnt; }
    let q = burn_square(ragged(p)) - 0.5;
    let low = floor(q);
    let at = mark_place(vec2i(low));
    if at.x < 0 { return burnt; }
    let f = q - low;
    for (var i = 0; i < 4; i++) {
        let o = vec2i(i & 1, i >> 1u);
        let one = fired(textureLoad(burn_marks, at + o, 0).r);
        if !one.burned { continue; }
        let w = mix(1.0 - f.x, f.x, f32(o.x)) * mix(1.0 - f.y, f.y, f32(o.y));
        burnt.black += w * blackened(one) * select(smoothstep(0.1, 1.5, one.age), 1.0, one.again);
        burnt.glow += w * one.heat * smoothstep(0.2, 1.0, one.age) * exp(-max(one.age - flame_seconds(one.heat), 0.0) / 6.0);
    }
    return burnt;
}

/// The place of a tree in `burnt_trees`, counted from 1, or 0 if it never burned.
fn burnt_tree(object: u32) -> u32 {
    if g.burn_time < 0.0 || object >= arrayLength(&tree_places) { return 0u; }
    return tree_places[object];
}

/// Seconds since the fire came to a place on a tree. Less than 0 before, and far less if it never will.
fn tree_age(tree: u32, p: vec3f) -> f32 {
    let t = burnt_trees[tree - 1u];
    let far = fire_far(p - t.at);
    if far < t.gone { return LONG_AGO; }
    if far > t.reach { return -LONG_AGO; }
    return select(seconds_since(t.lit), LONG_AGO, t.lit < 0.0) - far / PACE;
}

/// How far fire has to go. It climbs fast, and hardly goes down.
fn fire_far(way: vec3f) -> f32 {
    return length(vec3f(way.x, way.y * select(1.5, 0.6, way.y > 0.0), way.z));
}
