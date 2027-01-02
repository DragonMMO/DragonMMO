//use plants
//use ground
// Draws trees, rocks and plants.

@group(1) @binding(0) var<storage, read> objects: array<Object>;
@group(1) @binding(1) var<storage, read> batches: array<Batch>;
@group(1) @binding(2) var<storage, read> visible: array<vec2u>;
@group(2) @binding(0) var pictures: binding_array<texture_2d<f32>>;

var<immediate> view: u32;

struct Point {
    // Position in the box of the mesh, and the material.
    @location(0) at: vec4u,
    @location(1) normal: vec2f,
    @location(2) uv: vec2f,
}

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) away: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    // Shade inside the crown, and how dry.
    @location(3) shade: vec2f,
    // Where it was in the last frame.
    @location(4) old: vec3f,
    // Its material, its batch, its share of the pixels, and its place in `burnt_trees`, or 0. There are
    // many more corners than pixels in a wood, so what the batch knows is only looked up for pixels.
    @location(5) @interpolate(flat) what: vec4u,
    // Metres to the stalk of this kite, and its luck. Both triangles of a kite begin at its stalk.
    @location(6) @interpolate(flat) leaf: vec2f,
}

struct Placed {
    position: vec3f,
    normal: vec3f,
    local: vec3f,
}

fn turned(v: vec3f, object: Object) -> vec3f {
    let s = sin(object.yaw);
    let c = cos(object.yaw);
    let p = vec3f(v.x * c + v.z * s, v.y, v.z * c - v.x * s);
    // Leaning slides each height sideways, which is close enough for small angles.
    return vec3f(p.x + object.lean_x * p.y, p.y, p.z + object.lean_z * p.y);
}

/// Gusts travel with the wind, and each tree swings in its own time.
fn swing(object: Object, batch: Batch, up: f32, time: f32) -> vec3f {
    if batch.sway == 0.0 { return vec3f(0.0); }
    let speed = length(g.wind);
    let way = g.wind / max(speed, 0.01);
    let at = object.position.xz;
    let phase = f32(object.what >> 16u) * 0.0021;
    let gust = 0.55 + 0.45 * sin(dot(at, way) * 0.045 - time * 0.9) + 0.25 * sin(dot(at, way.yx) * 0.11 - time * 1.7);
    let slow = 5.0 / sqrt(batch.height * object.scale + 0.3);
    let swinging = 0.35 * sin(time * slow + phase) + 0.12 * sin(time * slow * 2.7 + phase * 3.0);
    let across = vec2f(-way.y, way.x) * 0.3 * sin(time * slow * 0.8 + phase * 2.0);
    let bent = up * up * batch.sway * speed * 0.1 * object.scale;
    let flat = (way * (gust * 0.7 + swinging) + across * gust) * bent;
    return vec3f(flat.x, -0.3 * dot(flat, flat) / max(batch.height * object.scale, 0.1), flat.y);
}

/// Small plants bend away from the camera, or a stem would fill the picture.
fn pushed(still: vec3f, batch: Batch, up: f32) -> vec3f {
    if batch.height > 2.5 || batch.sway == 0.0 { return vec3f(0.0); }
    // Slowly, or the front of a flower would pass through its back.
    let near = 1.0 - smoothstep(0.0, 1.2, length(still));
    return vec3f(still.x, -0.25, still.z) / max(length(still.xz), 0.25) * near * up * 0.20;
}

/// Deep in the crown it is dark, and leaves are lit as one round crown. The normal, and how open it is.
fn crown_at(local: vec3f, normal: vec3f, batch: Batch, leaf: bool) -> vec4f {
    if !leaf { return vec4f(normal, 1.0); }
    let middle = vec3f(0.0, batch.height * 0.55, 0.0);
    let out = (local - middle) / (batch.span * 0.5);
    let deep = saturate(length(out));
    // Small crowns are thin.
    let least = mix(0.80, 0.45, smoothstep(2.5, 9.0, batch.height));
    let inside = mix(least, 1.0, deep * deep) * mix(0.75, 1.0, saturate(out.y * 0.5 + 0.5));
    let round = normalize(out + vec3f(0.0, 0.25, 0.0));
    return vec4f(normalize(mix(normal * sign(dot(normal, round) + 0.001), round, 0.55)), inside);
}

// Seconds in which leaves next to each other burn away, one after the other.
const TOGETHER: f32 = 1.6;

/// Whether all leaves around a place have burned. Then the corners that say so go to the eye itself, and
/// a triangle with one of them has no area.
fn all_burned(burnt: u32, material: u32, p: vec3f) -> bool {
    return burnt > 0u && materials[material].transmission > 0.0 && tree_age(burnt, p) > TOGETHER + 0.7;
}

@vertex
fn vertex(point: Point, @builtin(instance_index) i: u32, @builtin(vertex_index) corner: u32) -> Seen {
    let one = visible[i];
    let batch = batches[one.x & (MOST_BATCHES - 1u)];
    let object = objects[one.x >> BATCH_BITS];
    let local = batch.low + vec3f(point.at.xyz) / 65535.0 * batch.span;
    let up = saturate(local.y / batch.height);
    let still = from_eye(object.position) + turned(local, object) * object.scale;
    let aside = pushed(still, batch, up);
    let away = still + aside + swing(object, batch, up, g.time);
    let old = still + aside + swing(object, batch, up, g.last_time);
    let normal = unpack_direction(point.normal);
    let rocky = materials[point.at.w].transmission < 0.0;

    var seen: Seen;
    seen.clip = g.clip * vec4f(away, 1.0);
    seen.away = away;
    seen.normal = turned(normal, object);
    if rocky {
        // A cliff leans back by sliding, which turns its front up.
        let c = cos(object.yaw);
        let s = sin(object.yaw);
        let flat = vec2f(normal.x * c + normal.z * s, normal.z * c - normal.x * s);
        seen.normal = vec3f(flat.x, normal.y - dot(flat, vec2f(object.lean_x, object.lean_z)), flat.y);
    }
    seen.uv = batch.uv_low + point.uv * batch.uv_span;
    seen.old = old;
    let dry = dryness(object.position.xz);
    let own = f32(object.what >> 16u) / 65535.0;
    var inside = 1.0;
    if materials[point.at.w].transmission > 0.0 {
        if batch.height > 2.5 {
            let crown = crown_at(local, normal, batch, true);
            inside = crown.w;
            seen.normal = turned(crown.xyz, object);
        } else {
            // Blades are dark at their foot.
            inside = mix(0.5, 1.0, sqrt(up));
            // From afar they are lit like the ground they cover, and close by like what they are.
            let ground = vec3f(object.lean_x, 1.0, object.lean_z);
            seen.normal = normalize(mix(seen.normal, ground, mix(0.20, 0.72, smoothstep(2.5, 14.0, length(away)))));
        }
    }
    // Small plants are marked by a number above 1.
    seen.shade = vec2f(inside, dry * 0.55 + own * 0.45 + select(0.0, 2.0, batch.height <= 2.5));
    seen.what = vec4u(point.at.w, one.x & (MOST_BATCHES - 1u), one.y, burnt_tree(one.x >> BATCH_BITS));
    seen.leaf = vec2f(length(away), f32(((corner + (one.x & (MOST_BATCHES - 1u)) + (object.what & 0xffff0000u)) * 2654435769u) >> 16u) / 65536.0);
    if all_burned(seen.what.w, point.at.w, still + g.eye) { seen.clip = vec4f(0.0); }
    return seen;
}

fn motion(seen: Seen) -> vec2f { return moved(g.steady * vec4f(seen.away, 1.0), g.before * vec4f(seen.old, 1.0)); }

@vertex
fn shadow(point: Point, @builtin(instance_index) i: u32) -> @builtin(position) vec4f {
    let one = visible[i];
    let batch = batches[one.x & (MOST_BATCHES - 1u)];
    let object = objects[one.x >> BATCH_BITS];
    let local = batch.low + vec3f(point.at.xyz) / 65535.0 * batch.span;
    let still = from_eye(object.position) + turned(local, object) * object.scale;
    let away = still + swing(object, batch, saturate(local.y / batch.height), g.time);
    if all_burned(burnt_tree(one.x >> BATCH_BITS), point.at.w, still + g.eye) { return vec4f(0.0); }
    return g.shadow_clip[view] * vec4f(away, 1.0);
}

@fragment
fn fragment(seen: Seen, @builtin(front_facing) front: bool) -> Written {
    return look(seen, front, Leaflet(true, vec2f(0.0), vec3f(0.5), 0.0));
}

/// Trees, and everything while its detail changes. This is slower, because the card can't know early
/// what will be hidden.
@fragment
fn changing(seen: Seen, @builtin(front_facing) front: bool) -> Written {
    let leaflet = leaflet_at(seen);
    if !has_pixel(seen.clip.xy, seen.what.z) || !leaflet.there { discard; }
    if seen.what.w > 0u && materials[seen.what.x].transmission > 0.0 && burnt_leaf(seen, leaflet) > 0.35 { discard; }
    return look(seen, front, leaflet);
}

/// Seconds since a leaf caught fire, or the bark there. Less than 0 before.
fn burnt_leaf(seen: Seen, leaflet: Leaflet) -> f32 {
    if materials[seen.what.x].transmission <= 0.0 { return min(tree_age(seen.what.w, seen.away + g.eye), LONG_AGO * 0.5); }
    let luck = fract(leaflet.luck.x + seen.leaf.y);
    return tree_age(seen.what.w, seen.away + g.eye) - luck * TOGETHER;
}

// Leaves of broad trees let more light through than needles.
const BROAD: f32 = 0.4;
// Metres that a leaf is long.
const LONG: f32 = 0.17;

/// A leaf of a tree. The mesh has kites of two triangles, which are larger the coarser it is. So each
/// one is cut into leaves of the right size, or into a twig with needles.
struct Leaflet {
    there: bool,
    // The place on it: across from -0.5 to 0.5, and from the stalk at 0 to the tip at 1.
    at: vec2f,
    luck: vec3f,
    // How well one can see single leaves, from 0 to 1.
    clear: f32,
}

/// Whether a leaf is at this place: across from its middle, and from the stalk at 0 to the tip at 1. It
/// always stays inside its kite, so one never sees the straight edges of the mesh.
fn on_leaf(p: vec2f, kite: vec2f) -> bool {
    let up = p.y - kite.y;
    let along = abs(up) / select(kite.y, 1.0 - kite.y, up > 0.0);
    let side = abs(p.x) / kite.x;
    // Leaves that are widest in the middle are those of maples, with five lobes.
    if kite.y > 0.45 {
        // From the tip or stalk at 0 to the widest place at 1.
        let t = side / max(side + along, 0.001);
        let dip = select(0.20 * abs(sin(t * 6.283)), 1.35 * t * (1.0 - t), up > 0.0);
        return side + along < 1.0 - dip - 0.06 * abs(fract(t * 5.0) * 2.0 - 1.0);
    }
    let left = 1.0 - along;
    return side < left * (1.0 - 0.45 * left) * (1.0 - 0.13 * fract(p.y * 9.0 + abs(p.x) * 2.0));
}

// Metres between needles.
const NEEDLE_GAP: f32 = 0.011;

/// A kite of needles is a branch from its stalk to its tip. Sprigs grow from it on both sides, and
/// needles from those. All lean to the tip.
fn needles_at(leaf: vec2f, size: vec2f, foot: f32, kite: vec3u, noise: f32) -> Leaflet {
    let out = abs(leaf.x) * size.x;
    let along = (leaf.y - 0.09) * size.y;
    let long = 0.91 * size.y;
    let side = u32(leaf.x > 0.0);
    // Widest a bit before the middle, as the mesh is.
    let reach = 0.2 * size.x * min(along / (0.47 * long), (long - along) / (0.53 * long));
    if reach <= 0.0 || out > reach { return Leaflet(false, leaf, vec3f(0.5), 0.0); }
    // Coarse meshes have larger kites, and those larger sprigs.
    let gap = long / 6.5;
    let place = (along - out * 0.70) / gap + f32(side) * 0.5 + 8.0;
    let luck = random3(kite + vec3u(u32(place), side, 3u));
    let away = abs(fract(place) - 0.5 + (luck.y - 0.5) * 0.25) * gap * 0.82;
    let ends = reach * (0.62 + 0.38 * luck.x);
    // A sprig gets thinner to its end.
    let wide = gap * 0.40 * (1.0 - 0.55 * smoothstep(0.3, 1.0, out / ends));
    let needles = 1.0 - smoothstep(0.35, 0.90, foot / NEEDLE_GAP);
    let share = away / wide;
    let own = random3(kite + vec3u(u32(max(out * 1.22 - away * 0.9, 0.0) / NEEDLE_GAP + 4.0), u32(place), side));
    let sharp = share < 0.65 + 0.35 * own.y && abs(fract((out * 1.22 - away * 0.9) / NEEDLE_GAP) - 0.5) * 2.0 < 0.78 - 0.40 * share;
    // What is too fine to see covers a part of each pixel, so the crown is soft.
    let blurred = noise < 1.05 - 0.90 * share;
    let on_sprig = out < ends && select(blurred, sharp || away < 0.0025, own.z < needles);
    // Twigs grow together where they get too small to see.
    let clear = 1.0 - smoothstep(0.35, 1.0, foot / gap);
    let whole = noise < 0.95 - 0.92 * out / reach;
    let there = select(whole, on_sprig, luck.z < clear) || out < max(0.004, foot * 0.35);
    return Leaflet(there, leaf, vec3f(luck.z, own.y, luck.y), clear);
}

fn leaflet_at(seen: Seen) -> Leaflet {
    let cell = fract((seen.uv + 0.004) * 3.0);
    let whole = vec2f(cell.x - 0.512, (cell.y - 0.097) / 0.83);
    let batch = batches[seen.what.y];
    let size = batch.leaf * vec2f(1.0, 0.83);
    // How much of the picture a pixel covers. Here, because the way through the code must be the same
    // for neighbours.
    let foot = length(max(abs(dpdx(seen.uv)), abs(dpdy(seen.uv))) * 3.0 * size) * g.ahead;
    // How thick a branch is: the faster its side turns, the thinner. Half of that, in metres.
    let thick = min(
        length(dpdx(seen.away)) / max(length(dpdx(seen.normal)), 1e-6),
        length(dpdy(seen.away)) / max(length(dpdy(seen.normal)), 1e-6),
    );
    if size.y == 0.0 || materials[seen.what.x].transmission <= 0.0 {
        // No twig of a tree touches the camera, and thin ones go with their leaves, or they would hang there bare.
        let reach = mix(vec2f(0.5, 1.0), vec2f(2.6, 3.6), smoothstep(0.011, 0.005, thick));
        let away = size.y == 0.0 || seen.leaf.x > mix(reach.x, reach.y, grain(seen.clip.xy + 5.0));
        return Leaflet(away, whole, vec3f(0.5), 0.0);
    }

    // No leaf right in front of the camera hides what is behind it. One after the other shrinks away.
    let first = 1.0 + 3.2 * seen.leaf.y;
    let left = smoothstep(first, first + 0.7, seen.leaf.x);
    if left < 0.35 { return Leaflet(false, whole, vec3f(0.5), 0.0); }
    let leaf = vec2f(0.0, 0.40) + (whole - vec2f(0.0, 0.40)) / left;
    let kite = vec3u(vec3f(seen.leaf.y * 65536.0, batch.leaf * 1000.0));

    if materials[seen.what.x].transmission < BROAD {
        return needles_at(leaf, size, foot, kite, grain(seen.clip.yx + 41.0 + seen.leaf.y * 64.0));
    }

    // Leaves get larger where they would be too small to see, until one is the whole kite. So the crown
    // looks as fine as the picture can show at every distance.
    let coarse = log2(max(foot * 2.4 / LONG, 1.0));
    let level = floor(coarse + grain(seen.clip.yx + 17.0 + seen.leaf.y * 64.0));
    let count = clamp(round(size.y / (LONG * exp2(level))), 1.0, 7.0);
    let slender = size.x < size.y * 0.62;
    let step = size.y / count;
    if left < 1.0 && !on_leaf(leaf, batch.kite) { return Leaflet(false, leaf, vec3f(0.5), 0.0); }
    let clear = 1.0 - smoothstep(0.35, 0.9, foot / step);
    // The last ones grow together.
    let grown = mix(2.6, 1.0, clear);
    if count < 1.5 {
        let middle = vec2f(0.0, batch.kite.y);
        return Leaflet(on_leaf(middle + (leaf - middle) / grown, batch.kite), leaf, random3(kite), clear);
    }
    let stretch = select(vec2f(1.0), vec2f(1.7, 1.0), slender);
    let q = leaf * size / step * stretch;
    // Metres from the middle of the kite to its edge.
    let half = vec2f(batch.kite.x * size.x, 0.5 * size.y);
    let inner = half.x * half.y / length(half);
    var found = Leaflet(false, leaf, vec3f(0.5), clear);
    var top = -1.0;
    for (var i = 0; i < 4; i++) {
        let place = floor(q - 0.5) + vec2f(f32(i & 1), f32(i >> 1));
        let luck = random3(kite + bitcast<vec3u>(vec3i(vec2i(place) + 64, i32(level))));
        var middle = place + 0.5 + (luck.xy - 0.5) * 0.55;
        // Leaves near the edge move inwards and are a bit smaller, so that the kite doesn't cut them.
        let heart = vec2f(0.0, batch.kite.y) * size / step * stretch;
        let away = (middle - heart) / stretch * step / size;
        let out = abs(away.x) / batch.kite.x + abs(away.y) / select(batch.kite.y, 1.0 - batch.kite.y, away.y > 0.0);
        if out > mix(9.0, 1.5, clear) { continue; }
        let room = inner / (0.68 * step);
        let kept = min(out, clamp(1.0 - 0.8 / room, 0.35, 1.0));
        middle = mix(middle, heart + (middle - heart) * kept / max(out, 0.001), clear);
        // Farther away a full crown matters more than whole leaves.
        let fits = mix(1.0, clamp((1.0 - kept) * room, mix(0.34, 1.0, smoothstep(4.0, 14.0, seen.leaf.x)), 1.0), clear);
        let d = (q - middle) / stretch;
        let turn = (luck.z - 0.5) * 2.6;
        let p = vec2f(d.x * cos(turn) - d.y * sin(turn), d.x * sin(turn) + d.y * cos(turn));
        let at = vec2f(p.x * size.y / size.x, p.y) / (1.35 * grown * fits) + vec2f(0.0, batch.kite.y);
        if luck.x > top && on_leaf(at, batch.kite) {
            top = luck.x;
            found = Leaflet(true, at, luck.yzx, clear);
        }
    }
    return found;
}

/// The place in the picture of a material. Birches are dark at the foot, which must not come again above.
fn picture_at(uv: vec2f, foot: f32) -> vec2f {
    if foot == 0.0 { return uv; }
    let above = uv.y - foot * 3.0;
    return vec2f(uv.x, select(uv.y / 3.0, foot + fract(above / (1.0 - foot)) * (1.0 - foot), above > 0.0));
}

/// No orange spots, and no yellow veins. Needles are darker than leaves, and more blue.
fn leaf_color(color: vec3f, transmission: f32) -> vec3f {
    return vec3f(min(color.r, color.g * 0.78), color.gb) * select(vec3f(1.0), vec3f(0.62, 0.70, 0.98), transmission < BROAD);
}

fn look(seen: Seen, front: bool, leaflet: Leaflet) -> Written {
    let m = materials[seen.what.x];
    if m.transmission < 0.0 {
        let stone = boulder(seen.away + g.eye, normalize(seen.normal) * select(-1.0, 1.0, front), dpdx(seen.away) * finer(), dpdy(seen.away) * finer(), seen.uv.x, seen.uv.y);
        return write(stone, motion(seen));
    }
    var s: Surface;
    var n = normalize(seen.normal);
    s.albedo = m.tint;
    // From afar small plants are lit like the ground (see `vertex`), but their leaves point everywhere
    // and scatter the sun. Lily pads do lie flat, and shine.
    let many = seen.shade.y >= 2.0 && m.transmission > BROAD;
    s.roughness = select(m.roughness, mix(m.roughness, 0.92, smoothstep(1.5, 14.0, seen.leaf.x)), many);
    s.occlusion = seen.shade.x;
    s.transmission = m.transmission;
    let dx = dpdx(seen.uv);
    let dy = dpdy(seen.uv);
    let uv = picture_at(seen.uv, m.foot);
    if m.color != NONE {
        // Where one kite is many leaves, the picture only gives the colour.
        let wide = select(1.0, 8.0, m.transmission > 0.0 && batches[seen.what.y].leaf.y > LONG * 1.8);
        s.albedo *= textureSampleGrad(pictures[m.color], fine_repeat, uv, dx * wide * finer(), dy * wide * finer()).rgb;
    }
    if m.transmission > 0.0 {
        // Leaves vary from tree to tree and from place to place.
        let small = seen.shade.y >= 2.0;
        let dry = seen.shade.y - select(0.0, 2.0, small);
        if small {
            // What is green in the grass takes the colour of the ground under it.
            let green = smoothstep(0.0, 0.03, s.albedo.g - max(s.albedo.r * 0.95, s.albedo.b * 1.3));
            let ground = mix(vec3f(0.088, 0.128, 0.026), vec3f(0.185, 0.166, 0.056), dry) * (0.25 + brightness(s.albedo) * 6.0);
            s.albedo = mix(s.albedo, ground, green * m.ground);
        } else {
            s.albedo = leaf_color(s.albedo, m.transmission);
            // A twig of needles has no side that could mirror the sky.
            if m.transmission < BROAD { s.roughness = max(s.roughness, 0.97); }
            s.albedo *= mix(vec3f(1.05, 1.56, 0.78), vec3f(1.66, 1.72, 0.68), dry);
            if leaflet.clear > 0.0 {
                // Each leaf has its own colour and turn, and those of broad trees have veins.
                s.albedo *= 1.0 + (leaflet.luck.x - 0.5) * 0.60 * leaflet.clear;
                n = normalize(n + (leaflet.luck - 0.5) * select(0.4, 0.9, m.transmission > BROAD) * leaflet.clear);
                if m.transmission > BROAD {
                    let p = leaflet.at;
                    let side = abs(fract((p.y - abs(p.x) * 0.8) * 7.0) - 0.5);
                    let vein = max(smoothstep(0.022, 0.006, abs(p.x)), 0.55 * smoothstep(0.10, 0.02, side));
                    s.albedo *= 1.0 + 0.22 * vein * smoothstep(14.0, 6.0, length(seen.away));
                }
            }
        }
        let near = 1.0 - smoothstep(8.0, 30.0, length(seen.away));
        if !small && near > 0.0 {
            // Close by each leaf is a flat sheet with its own light, and the crown is less of a ball.
            var flat = normalize(cross(dpdy(seen.away), dpdx(seen.away)));
            if dot(flat, n) < 0.0 { flat = -flat; }
            // Needles stand to all sides, so a twig has no flat face.
            n = normalize(mix(n, flat, select(0.0, 0.75, m.transmission > BROAD) * near));
            s.occlusion = mix(s.occlusion, 1.0, 0.6 * near);
        }
        if dot(n, seen.away) > 0.0 && !front { n = normalize(n - seen.away / length(seen.away) * dot(n, seen.away) / length(seen.away) * 0.6); }
    } else if !front {
        n = -n;
    }
    if seen.what.w > 0u {
        let age = burnt_leaf(seen, leaflet);
        if m.transmission > 0.0 {
            // It dries and curls up before it burns.
            s.albedo = mix(s.albedo, brightness(s.albedo) * vec3f(1.9, 1.05, 0.40), smoothstep(-1.6, -0.3, age));
            s.albedo *= 1.0 - 0.93 * smoothstep(-0.1, 0.25, age);
            if age > 0.0 { s.transmission = 0.0; }
        } else {
            let old = noises(vec2f(seen.away.x + g.eye.x + seen.away.z + g.eye.z, seen.away.y + g.eye.y), 3.1, 0.02);
            s.albedo *= mix(1.0, mix(0.10, 0.26, old.r), smoothstep(0.0, 2.0, age));
        }
    }
    let far = length(seen.away);
    if far < 90.0 && m.normal != NONE {
        // The ways of u and v on the surface, from the picture itself.
        let px = dpdx(seen.away);
        let py = dpdy(seen.away);
        let a = cross(py, n);
        let b = cross(n, px);
        let t = a * dx.x + b * dy.x;
        let u = a * dx.y + b * dy.y;
        let size = max(dot(t, t), dot(u, u));
        if size > 1e-20 {
            let shape = textureSampleGrad(pictures[m.normal], fine_repeat, uv, dx * finer(), dy * finer()).xy * 2.0 - 1.0;
            let much = 1.0 - smoothstep(50.0, 90.0, far);
            n = normalize(n + (t * shape.x + u * shape.y) * inverseSqrt(size) * much);
        }
        let more = textureSampleGrad(pictures[m.surface], fine_repeat, uv, dx * finer(), dy * finer());
        s.occlusion *= mix(1.0, more.r, much_near(far));
        s.roughness = mix(s.roughness, more.g, much_near(far));
    }
    s.normal = n;
    return write(s, motion(seen));
}

fn much_near(far: f32) -> f32 { return 1.0 - smoothstep(50.0, 90.0, far); }
