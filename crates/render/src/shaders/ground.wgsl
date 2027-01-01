//use shared
//use surface
//use meadow
//use burnt
// How ground and rock look at a point. Land, cliffs, rock blocks and the cave share it. Everything
// follows from the place in the world, so where a cliff meets the land no seam shows.

const GRASS = 0; const MOSS = 1; const SOIL = 2; const MUD = 3;
const PEBBLES = 4; const SAND = 5; const ROCK = 6; const EARTH = 7;

// Layers of the ground textures.
const T_MOSS = 1; const T_MUD = 2; const T_PEBBLES = 3; const T_ROCK = 4;
const T_SOIL = 5; const T_TRAIL = 6; const T_CLIFF = 7; const T_SCREE = 8; const T_MEADOW = 9;
const T_WALL = 10; const T_STONE = 11; const T_SAND = 12;

struct Layer {
    color: vec4f,
    shape: vec4f,
}

/// Reads a texture that covers `metres`. Farther away a larger, turned copy joins in, so no pattern shows.
fn read_layer(layer: i32, metres: f32, uv: vec2f, dx: vec2f, dy: vec2f) -> Layer {
    let scale = 1.0 / metres;
    var a = textureSampleGrad(ground_color, fine_repeat, uv * scale, layer, dx * scale, dy * scale);
    let b = textureSampleGrad(ground_shape, fine_repeat, uv * scale, layer, dx * scale, dy * scale);
    let foot = max(length(dx), length(dy));
    let far = smoothstep(0.004, 0.03, foot);
    let near = 1.0 - smoothstep(0.0015, 0.0070, foot);
    if near > 0.0 {
        // Right in front of the eye fine grain joins in, or more of the same plants. Stones made
        // smaller would look like a mosaic.
        let fine = select(T_ROCK, layer, layer == T_MEADOW || layer == T_MOSS || layer == T_SAND);
        let small = vec2f(uv.x * 0.6 + uv.y * 0.8, uv.y * 0.6 - uv.x * 0.8) * scale * 4.7;
        let c = textureSampleGrad(ground_color, fine_repeat, small, fine, dx * scale * 4.7, dy * scale * 4.7);
        let mean = textureSampleLevel(ground_color, fine_repeat, small, fine, 20.0);
        a = vec4f(a.rgb * mix(1.0, brightness(c.rgb) / brightness(mean.rgb), near * 0.55), a.a);
    }
    if far > 0.0 {
        let turned = vec2f(uv.x * 0.8 - uv.y * 0.6, uv.x * 0.6 + uv.y * 0.8) * scale * 0.17;
        let shrink = scale * 0.17;
        let c = textureSampleGrad(ground_color, fine_repeat, turned, layer, dx * shrink, dy * shrink);
        a = mix(a, c, far * 0.6);
    }
    return Layer(a, b);
}

/// Adds the small shape of a texture to a normal. `u` and `v` are the ways its axes run.
fn bend(n: vec3f, u: vec3f, v: vec3f, shape: vec4f, much: f32) -> vec3f {
    let d = (shape.xy * 2.0 - 1.0) * much;
    return normalize(n + u * d.x + v * d.y);
}

struct Wall {
    // Colour as a share of the mean, and height.
    color: vec4f,
    // Turn of the normal, roughness and occlusion.
    turn: vec3f,
    rough: f32,
    open: f32,
}

/// A rock texture put on from the sides that a surface faces most.
fn wrapped(layer: i32, metres: f32, p: vec3f, n: vec3f, dx: vec3f, dy: vec3f) -> Wall {
    var w = max(abs(n) - 0.22, vec3f(0.0));
    w *= w * w;
    // At ledges the smooth normal says little about how a triangle lies, and a side that it turns away from would smear.
    let face = cross(dx, dy);
    w *= smoothstep(vec3f(0.10), vec3f(0.55), abs(face) / max(length(face), 1e-20)) + 1e-4;
    w /= w.x + w.y + w.z;
    let scale = 1.0 / metres;
    var wall = Wall(vec4f(0.0), vec3f(0.0), 0.0, 0.0);
    var sum = 0.0;
    for (var side = 0; side < 3; side++) {
        let share = w[side];
        if share < 0.06 { continue; }
        var uv: vec2f;
        var gx: vec2f;
        var gy: vec2f;
        if side == 0 {
            uv = p.zy + 3.7;
            gx = dx.zy;
            gy = dy.zy;
        } else if side == 1 {
            uv = p.xz;
            gx = dx.xz;
            gy = dy.xz;
        } else {
            uv = p.xy;
            gx = dx.xy;
            gy = dy.xy;
        }
        // Beds and ledges would look odd on slopes and flat rock, so cracked stone and blocks lie there.
        var what = layer;
        if side == 1 && layer == T_CLIFF { what = T_STONE; }
        if side == 1 && layer == T_WALL { what = T_SCREE; }
        let color = textureSampleGrad(ground_color, fine_repeat, uv * scale, what, gx * scale, gy * scale);
        let shape = textureSampleGrad(ground_shape, fine_repeat, uv * scale, what, gx * scale, gy * scale);
        let d = shape.xy * 2.0 - 1.0;
        if side == 0 { wall.turn += vec3f(0.0, d.y, d.x) * share; }
        else if side == 1 { wall.turn += vec3f(d.x, 0.0, d.y) * share; }
        else { wall.turn += vec3f(d.x, d.y, 0.0) * share; }
        wall.color += color * share;
        wall.rough += shape.z * share;
        wall.open += shape.w * share;
        sum += share;
    }
    return Wall(wall.color / sum, wall.turn / sum, wall.rough / sum, wall.open / sum);
}

/// The layers of the rock: how light and how red each height is. They bend a little over the land.
fn beds(p: vec3f, foot: f32) -> vec3f {
    let warp = noises(p.xz, 940.0, 2.0).rg;
    let y = p.y + 34.0 * (warp.x - 0.5) + 0.035 * p.x - 0.02 * p.z;
    let wide = noises(vec2f(y, warp.y * 30.0), 310.0, foot);
    let thin = noises(vec2f(y, warp.x * 9.0), 58.0, foot);
    return vec3f(wide.r * 0.6 + thin.r * 0.4, wide.g * 0.45 + thin.g * 0.55, thin.a);
}

// Mean light of the texture of walls.
const WALL_LIGHT: f32 = 0.23;

/// Bare rock.
fn rock(p: vec3f, n: vec3f, dx: vec3f, dy: vec3f) -> Surface {
    let foot = max(length(dx), length(dy));
    let warm = land_woods(p.xz, 0.0).warm;
    let bed = beds(p, foot);
    let steep = 1.0 - smoothstep(0.35, 0.80, n.y);

    // From near to far: slabs, then ledges and blocks, then whole steps of the wall. Each one fades
    // before it would show as a pattern that repeats, so mostly two are read.
    var light = vec3f(1.0);
    var turn = vec3f(0.0);
    var open = 1.0;
    var roughness = 0.8;
    let slabs = 1.0 - smoothstep(0.05, 0.24, foot);
    if slabs > 0.0 {
        let main = wrapped(T_CLIFF, 11.0, p, n, dx, dy);
        light = mix(light, main.color.rgb / 0.265, slabs);
        turn = main.turn * slabs;
        open = mix(1.0, main.open, slabs);
        roughness = mix(roughness, main.rough, slabs);
    }
    let ledges = smoothstep(0.004, 0.030, foot);
    if ledges > 0.0 {
        let wall = wrapped(T_WALL, 64.0, p, n, dx, dy);
        light *= mix(vec3f(1.0), wall.color.rgb / WALL_LIGHT, ledges * 0.8);
        light *= mix(1.0, 0.72 + 0.56 * noises(vec2f(p.x + p.z, p.y * 2.3), 230.0, foot).g, ledges);
        turn += wall.turn * ledges;
        open *= mix(1.0, wall.open, ledges * 0.7);
    }
    let steps = smoothstep(0.16, 0.80, foot);
    if steps > 0.0 {
        let huge = wrapped(T_WALL, 290.0, p + 31.0, n, dx, dy);
        light *= mix(vec3f(1.0), huge.color.rgb / WALL_LIGHT, steps * 0.8);
        turn += huge.turn * steps;
        open *= mix(1.0, huge.open, steps * 0.6);
    }
    let close = 1.0 - smoothstep(0.006, 0.040, foot);
    if close > 0.0 {
        let grain = wrapped(T_STONE, 2.6, p + 1.3, n, dx, dy);
        light *= mix(vec3f(1.0), vec3f(brightness(grain.color.rgb)) / 0.27, close * 0.85);
        turn += grain.turn * close * 0.7;
        open *= mix(1.0, grain.open, close * 0.8);
    }
    let tiny = 1.0 - smoothstep(0.002, 0.009, foot);
    if tiny > 0.0 {
        // Crystals and pits, for eyes right above the rock.
        let grit = wrapped(T_STONE, 0.55, p.zxy, n.zxy, dx.zxy, dy.zxy);
        light *= mix(1.0, brightness(grit.color.rgb) / 0.27, tiny * 0.7);
        turn += grit.turn.yzx * tiny * 0.75;
        open *= mix(1.0, grit.open, tiny * 0.7);
    }

    // Grey limestone, or red sandstone with paler layers.
    let grey = mix(vec3f(0.290, 0.280, 0.260), vec3f(0.455, 0.440, 0.405), smoothstep(0.25, 0.75, bed.x));
    let red = mix(
        mix(vec3f(0.300, 0.155, 0.100), vec3f(0.450, 0.270, 0.170), smoothstep(0.30, 0.62, bed.x)),
        vec3f(0.560, 0.450, 0.335),
        smoothstep(0.58, 0.80, bed.y),
    );
    var color = mix(grey, red, warm) * light;
    // Water leaves dark streaks on walls, and lichen grows where it is damp.
    let along = p.x * 0.8 + p.z * 0.6;
    let streak = noises(vec2f(along, p.y * 0.07), 47.0, foot * 0.5);
    let wet = smoothstep(0.52, 0.80, streak.r) * steep;
    color *= mix(vec3f(1.0), vec3f(0.50, 0.50, 0.52), wet * 0.8);
    let spot = noises(p.xz + p.y * vec2f(0.8, -0.6), 39.0, foot);
    color = mix(color, color * vec3f(1.16, 1.08, 0.92), smoothstep(0.5, 0.8, spot.r) * 0.5);
    let lichen = smoothstep(0.60, 0.82, spot.g) * (1.0 - warm) * (1.0 - smoothstep(500.0, 900.0, p.y));
    color = mix(color, vec3f(0.135, 0.150, 0.075) * light, lichen * 0.35);
    // The sea keeps the foot of cliffs dark and green.
    let tide = smoothstep(5.0, 1.0, p.y + (spot.b - 0.5) * 3.0);
    color = mix(color, color * vec3f(0.36, 0.40, 0.34), tide);
    roughness = mix(roughness, 0.45, tide * 0.7);

    var s: Surface;
    s.albedo = min(color, vec3f(0.75));
    // Soft layers are worn back, so walls catch the light in long lines.
    let ledge = (bed.z - 0.5) * 1.1 * steep;
    s.normal = normalize(n + turn * 1.05 + vec3f(0.0, ledge, 0.0));
    s.roughness = roughness;
    s.occlusion = open;
    s.transmission = 0.0;
    return s;
}

/// Metres that tufts of grass stand above the ground, about as tall as the blades there.
fn tuft_top(p: vec2f, foot: f32) -> f32 {
    let clump = noises(p, 23.0, foot).a;
    return 0.42 * clump * clump + 0.34 * noises(p, 71.0, foot).r;
}

/// Grass as a whole. Near the camera single blades stand on it, so there it is what lies between them.
fn turf(p: vec3f, n: vec3f, dx: vec3f, dy: vec3f) -> Layer {
    let foot = max(length(dx), length(dy));
    let short = lawn_at(p.xz);
    let size = select(3.2, 1.4, short > 0.5);
    var l = read_layer(T_MEADOW, size, p.xz, dx.xz, dy.xz);
    let grain = l.color.rgb / vec3f(0.106, 0.144, 0.034);
    // Tufts, far enough away that single blades don't show.
    let tufts = noises(p.xz, 23.0, foot);
    let wind = gust(p.xz, foot);
    let deep = (0.74 + 0.52 * tufts.a) * (1.0 + (wind - 0.5) * 0.42);
    var color = meadow_color(p, foot) * mix(vec3f(1.0), grain, 0.8) * deep;
    let bloom = flowers(p.xz, foot);
    // Single heads show as dots until they are too small.
    let dots = smoothstep(0.46, 0.66, noises(p.xz, 2.3, foot).a * 0.7 + noises(p.xz, 9.0, foot).b * 0.3);
    // Close by, blades and plants bear the flowers.
    let painted = 0.75 * smoothstep(5.0, 50.0, distance(p, g.eye));
    color = mix(color, bloom.rgb * (0.7 + 0.5 * tufts.b), bloom.a * dots * painted);
    let between = mix(mix(0.50, 0.74, short), 1.0, smoothstep(4.0, 75.0, distance(p, g.eye)));
    l.color = vec4f(color * between, l.color.a);
    // Matted stalks and soil, which are duller than a single leaf.
    l.shape.z = mix(l.shape.z, 1.0, 0.5);
    // Where blades end, the ground itself rises and falls like their tips. Otherwise a meadow would
    // look mown from there on.
    let relief = smoothstep(12.0, 60.0, distance(p, g.eye)) * mix(1.0, 0.44, short) * mix(1.0, 0.3, smoothstep(330.0, 720.0, p.y));
    if relief > 0.0 {
        let step = max(0.45, foot);
        let here = tuft_top(p.xz, foot);
        let rise = vec2f(tuft_top(p.xz + vec2f(step, 0.0), foot), tuft_top(p.xz + vec2f(0.0, step), foot)) - here;
        let turn = l.shape.xy - rise / step * relief * 0.75;
        l.shape = vec4f(turn, l.shape.zw);
    }
    return l;
}

/// Everything else that lies flat.
fn flat_ground(material: i32, p: vec3f, n: vec3f, dx: vec3f, dy: vec3f) -> Layer {
    let foot = max(length(dx), length(dy));
    let wide = noises(p.xz, 190.0, foot);
    let near = noises(p.xz, 31.0, foot);
    let tone = 0.80 + 0.28 * wide.r + 0.16 * near.g;
    var l: Layer;
    switch material {
        case MOSS: {
            l = read_layer(T_MOSS, 2.4, p.xz, dx.xz, dy.xz);
            l.color = vec4f(l.color.rgb * mix(vec3f(0.62, 0.86, 0.50), vec3f(1.10, 1.08, 0.70), wide.g), l.color.a);
        }
        case SOIL: {
            l = read_layer(T_SOIL, 2.8, p.xz, dx.xz, dy.xz);
            // Here and there moss and low green grow over the leaves.
            let green = smoothstep(0.52, 0.74, near.b * 0.5 + wide.g * 0.5);
            let brown = l.color.rgb * vec3f(1.75, 1.62, 1.45) * (0.82 + 0.36 * near.r);
            l.color = vec4f(mix(brown, brightness(l.color.rgb) * vec3f(1.15, 1.70, 0.52), green * 0.65), l.color.a);
        }
        case MUD: { l = read_layer(T_MUD, 3.0, p.xz, dx.xz, dy.xz); }
        case SAND: {
            l = read_layer(T_SAND, 3.0, p.xz, dx.xz, dy.xz);
            let dents = noises(p.xz, 7.0, foot);
            // The sea wets what its waves reach. Higher up it leaves weed and shells in a line.
            let wet = smoothstep(0.85, 0.42, p.y + (near.g - 0.5) * 0.30);
            let damp = smoothstep(1.15, 0.6, p.y + (near.g - 0.5) * 0.5);
            var color = l.color.rgb * mix(vec3f(0.90, 0.88, 0.85), vec3f(1.10, 1.12, 1.16), wide.g * 0.6 + dents.g * 0.4);
            color *= mix(1.0, 0.78, damp) * mix(vec3f(1.0), vec3f(0.52, 0.49, 0.46), wet);
            let line = min(abs(p.y - 1.15 - (near.r - 0.5) * 0.7), abs(p.y - 1.75 - (near.b - 0.5) * 0.9) * 1.6);
            // Thin strands, matted here and there.
            let bits = noises(p.xz + dents.rg * 0.5, 0.83, foot);
            let strands = smoothstep(0.075, 0.02, abs(bits.r - 0.5)) + smoothstep(0.06, 0.02, abs(bits.b - 0.5));
            let matted = smoothstep(0.42, 0.66, noises(p.zx, 3.1, foot).r * 0.6 + dents.a * 0.4);
            let weed = smoothstep(0.22, 0.0, line) * matted * mix(0.35, saturate(strands), 1.0 - smoothstep(0.004, 0.03, foot));
            color = mix(color, vec3f(0.085, 0.066, 0.034), weed * 0.85);
            l.color = vec4f(color, 0.2 + l.color.a * 0.4);
            // Water fills the ripples.
            l.shape = vec4f(mix(l.shape.xy, vec2f(0.5), wet * 0.80), mix(l.shape.z, 0.22, wet), mix(l.shape.w, 1.0, wet * 0.7));
        }
        case PEBBLES: {
            // Round ones by the water, and broken stones on slopes, in the colour of the rock there.
            let slope = smoothstep(20.0, 45.0, p.y);
            if slope > 0.5 {
                l = read_layer(T_SCREE, 5.0, p.xz, dx.xz, dy.xz);
                let warm = land_woods(p.xz, 0.0).warm;
                l.color = vec4f(l.color.rgb * mix(vec3f(1.05, 1.02, 0.97), vec3f(1.45, 0.86, 0.58), warm), l.color.a);
            } else {
                l = read_layer(T_PEBBLES, 2.4, p.xz, dx.xz, dy.xz);
            }
        }
        default: {
            l = read_layer(T_TRAIL, 3.0, p.xz, dx.xz, dy.xz);
            let warm = land_woods(p.xz, 0.0).warm;
            let grain = brightness(l.color.rgb) / 0.13;
            var color = l.color.rgb * mix(vec3f(0.90, 0.92, 0.88), vec3f(1.30, 0.84, 0.62), warm);
            // High up and on slopes it is gravel in the colour of the rock, and thin turf where it can hold on.
            let high = max(smoothstep(220.0, 420.0, p.y + (wide.b - 0.5) * 160.0), smoothstep(0.95, 0.84, n.y)) * (1.0 - warm);
            if high > 0.0 {
                let stones = mix(vec3f(0.250, 0.238, 0.212), vec3f(0.345, 0.330, 0.300), near.r) * mix(1.0, grain, 0.7);
                let turf = mix(vec3f(0.092, 0.112, 0.036), vec3f(0.150, 0.142, 0.055), near.b) * mix(1.0, grain, 0.5);
                let holds = smoothstep(0.70, 0.86, n.y + (near.a - 0.5) * 0.20) * smoothstep(1020.0, 760.0, p.y + (wide.r - 0.5) * 300.0);
                color = mix(color, mix(stones, turf, holds), high);
            }
            l.color = vec4f(color, l.color.a);
        }
    }
    l.color = vec4f(l.color.rgb * tone, l.color.a);
    return l;
}

/// Mixes up to three materials. The one that stands higher in its texture wins at the edges.
fn ground(p: vec3f, n: vec3f, dx: vec3f, dy: vec3f, first: vec4f, second: vec4f) -> Surface {
    var shares = array<f32, 8>(first.x, first.y, first.z, first.w, second.x, second.y, second.z, second.w);
    // Too steep for soil: rock shows. Its edge is ragged.
    let foot = max(length(dx), length(dy));
    let rag = noises(p.xz + p.y * vec2f(0.4, 0.3), 27.0, foot).r - 0.5;
    let steep = smoothstep(0.80, 0.64, n.y + rag * 0.28);
    for (var i = 0; i < 8; i++) {
        if i != ROCK { shares[i] *= 1.0 - steep; }
    }
    shares[ROCK] = max(shares[ROCK], steep);

    var s: Surface;
    s.normal = vec3f(0.0);
    var top = 0.0;
    var weights = vec3f(0.0);
    var found = array<Surface, 3>();
    for (var k = 0; k < 3; k++) {
        var best = 0;
        for (var i = 1; i < 8; i++) {
            if shares[i] > shares[best] { best = i; }
        }
        let share = shares[best];
        shares[best] = 0.0;
        if share < 0.06 { break; }
        var height: f32;
        if best == ROCK {
            found[k] = rock(p, n, dx, dy);
            height = 0.35 + brightness(found[k].albedo) * 0.6;
        } else {
            var l: Layer;
            if best == GRASS { l = turf(p, n, dx, dy); } else { l = flat_ground(best, p, n, dx, dy); }
            found[k] = Surface(
                l.color.rgb,
                bend(n, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), l.shape, 0.85),
                l.shape.z,
                l.shape.w,
                select(0.0, 0.34, best == GRASS),
            );
            height = l.color.a;
        }
        weights[k] = share + height * 0.45;
        top = max(top, weights[k]);
    }
    weights = max(weights - (top - 0.14), vec3f(0.0));
    weights /= weights.x + weights.y + weights.z;
    for (var k = 0; k < 3; k++) {
        if weights[k] <= 0.0 { continue; }
        s.albedo += found[k].albedo * weights[k];
        s.normal += found[k].normal * weights[k];
        s.roughness += found[k].roughness * weights[k];
        s.occlusion += found[k].occlusion * weights[k];
        s.transmission += found[k].transmission * weights[k];
    }
    s.normal = normalize(s.normal);
    return s;
}

/// A surface after fire. `soft` is 1 for what burns itself, and 0 for stone, which only gets soot.
fn charred(s: Surface, p: vec3f, foot: f32, soft: f32) -> Surface {
    let burnt = burnt_at(p.xz, foot);
    if burnt.black <= 0.0 { return s; }
    let at = p.xz + p.y * vec2f(0.4, 0.3);
    // Sizes that don't fit into each other, so nothing repeats.
    let wide = noises(at, 17.3, foot);
    let near = mix(noises(at.yx, 4.7, foot), wide, 0.4);
    let fine = noises(at, 0.97, foot);
    let edge = burnt.black + (near.r - 0.5) * 0.7 + (fine.r - 0.5) * 0.45;
    let much = smoothstep(0.30, 0.95, edge);
    // Around it the heat has dried everything.
    let singed = smoothstep(0.0, 0.45, edge) * soft;
    let light = brightness(s.albedo);
    let stubble = mix(vec3f(0.0165, 0.0145, 0.0125), vec3f(0.0052, 0.0050, 0.0048), smoothstep(0.35, 0.60, near.g)) * (0.25 + 7.0 * light) * (0.55 + 0.9 * fine.r);
    let ash = vec3f(0.128, 0.124, 0.118) * (0.3 + 0.9 * fine.g + 2.5 * light);
    let black = mix(stubble, ash, smoothstep(0.54, 0.76, near.b * 0.55 + fine.b * 0.45) * 0.50);
    let soot = s.albedo * mix(0.42, 0.14, smoothstep(0.3, 0.7, near.g * 0.6 + fine.g * 0.4));
    var r = s;
    r.albedo = mix(s.albedo, light * vec3f(1.45, 0.98, 0.48), singed * 0.85);
    r.albedo = mix(r.albedo, mix(soot, black, soft), much * mix(0.85, 1.0, soft));
    r.roughness = mix(s.roughness, 0.95, much);
    r.transmission = select(s.transmission, 0.0, much > 0.4);
    return r;
}

/// Rock that lies on the land or stands in it, with turf where it is flat. `open` is how much light
/// gets there, and `edge` is less than 1 on worn edges.
fn boulder(p: vec3f, n: vec3f, dx: vec3f, dy: vec3f, open: f32, edge: f32) -> Surface {
    var s = rock(p, n, dx, dy);
    let foot = max(length(dx), length(dy));
    s.albedo *= mix(0.80, 1.0, open) * mix(1.18, 1.0, smoothstep(0.35, 0.9, edge));
    let at = p.xz * 1.3 + p.y * vec2f(0.4, 0.3);
    let wide = noises(at, 13.0, foot);
    let small = noises(at, 2.9, foot);
    let high = smoothstep(980.0, 620.0, p.y) * smoothstep(5.0, 11.0, p.y) * smoothstep(0.25, 0.6, open);
    // Plants start in cracks and hollows, and stones between them stay bare.
    let crack = (1.0 - s.occlusion) * 0.30 - (brightness(s.albedo) - 0.30) * 0.30;
    let flat = n.y + (wide.r - 0.5) * 0.45 + (small.r - 0.5) * 0.30 + crack;
    let green = smoothstep(0.68, 1.02, flat) * high;
    if green > 0.0 {
        let l = turf(p, n, dx, dy);
        // Moss and dry stalks lie around the turf, and thin out over the rock.
        let moss = mix(vec3f(0.085, 0.092, 0.030), vec3f(0.215, 0.185, 0.085), small.g) * (0.55 + 0.9 * small.b);
        let around = smoothstep(0.02, 0.50, green + (small.b - 0.5) * 0.5) * 0.75;
        s.albedo = mix(s.albedo, moss, around);
        let t = smoothstep(0.38, 0.86, green + (l.color.a - 0.5) * 0.45 + (small.a - 0.5) * 0.5);
        // No blades stand here, so it is as light as they would be.
        let blades = 1.0 / mix(0.50, 1.0, smoothstep(4.0, 75.0, distance(p, g.eye)));
        // Little earth holds little water. So it is drier than a meadow, most of all at its edges, and grows in tufts.
        let tufts = noises(at, 0.83, foot);
        let dry = smoothstep(0.30, 0.78, wide.b * 0.35 + small.g * 0.35 + tufts.r * 0.30 + (1.0 - t) * 0.25);
        let olive = brightness(l.color.rgb) * mix(vec3f(1.22, 1.12, 0.36), vec3f(1.72, 1.20, 0.52), dry);
        let grown = mix(l.color.rgb, olive, 0.60 + 0.35 * dry) * mix(0.62, 1.16, smoothstep(0.28, 0.66, tufts.g * 0.6 + small.b * 0.4));
        s.albedo = mix(s.albedo, grown * mix(1.0, blades, 0.7), t);
        s.normal = normalize(mix(s.normal, bend(n, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), l.shape, 1.0), max(t, around * 0.4)));
        s.roughness = mix(s.roughness, 0.92, max(t, around));
        s.occlusion = mix(s.occlusion, l.shape.w, t);
        s.transmission = select(s.transmission, 0.34, t > 0.6);
    }
    s.occlusion *= mix(0.30, 1.0, open);
    if g.burn_time < 0.0 { return s; }
    // Flames on the ground reach a few metres up.
    let above = p.y - land_at(p.xz);
    if above > 5.0 { return s; }
    return charred(s, p, foot, green * 0.8);
}

/// The free-standing blocks: old grey stone with pits, pale and dark in turns, under a thick mat of turf.
fn block(p: vec3f, n: vec3f, dx: vec3f, dy: vec3f, open: f32) -> Surface {
    let foot = max(length(dx), length(dy));
    // Two sizes of the same stone. The larger one is turned, so they don't line up.
    let main = wrapped(T_ROCK, 6.3, p, n, dx, dy);
    let grain = wrapped(T_ROCK, 1.7, p.zxy + 3.1, n.zxy, dx.zxy, dy.zxy);
    let near = 1.0 - smoothstep(0.004, 0.022, foot);
    let tone = brightness(main.color.rgb) / 0.155;
    let fine = brightness(grain.color.rgb) / 0.155;
    var light = mix(1.0, tone, 0.85) * mix(1.0, fine, 0.25 + 0.40 * near);
    var turn = main.turn + grain.turn.yzx * (0.35 + 0.45 * near);
    var open_here = main.open * mix(1.0, grain.open, 0.35 + 0.5 * near);

    // Weather bleaches it in large patches, and water leaves others dark.
    let a = noises(vec2f(p.x * 0.8 + p.z * 0.6, p.y * 1.1), 11.0, foot);
    let b = noises(vec2f(p.z * 0.8 - p.x * 0.6, p.y * 1.1 + 3.0), 11.0, foot);
    let side = smoothstep(0.25, 0.75, abs(n.x * 0.6 - n.z * 0.8));
    let patches = mix(b, a, side);
    let pale = smoothstep(0.34, 0.70, patches.r * 0.62 + patches.b * 0.38);
    var color = mix(vec3f(0.158, 0.150, 0.128), vec3f(0.445, 0.425, 0.366), pale) * light;
    let rust = smoothstep(0.56, 0.78, patches.g);
    color *= mix(vec3f(1.0), vec3f(1.12, 0.99, 0.80), rust * 0.75);
    // Dark streaks under the turf, and where rain runs down.
    let streak = noises(vec2f(p.x * 0.8 + p.z * 0.6, p.y * 0.10), 13.0, foot * 0.5).r;
    color *= mix(1.0, 0.52, smoothstep(0.55, 0.80, streak) * smoothstep(0.7, 0.3, n.y));
    let lichen = smoothstep(0.62, 0.80, noises(p.xz + p.y * vec2f(0.8, -0.6), 5.3, foot).g);
    color = mix(color, vec3f(0.200, 0.205, 0.120) * light, lichen * 0.45);

    var s = Surface(min(color, vec3f(0.75)), normalize(n + turn * 0.95), mix(main.rough, 0.85, 0.5), open_here, 0.0);
    s.albedo *= mix(0.72, 1.0, open);

    // Turf covers whatever is flat enough, with a ragged hem of moss and roots.
    let small = noises(p.xz * 1.3 + p.y * vec2f(0.4, 0.3), 2.9, foot);
    let tiny = noises(p.xz + p.y * vec2f(0.5, 0.7), 0.7, foot);
    let ragged = (small.r - 0.5) * 0.22 + (tiny.g - 0.5) * 0.20 + (patches.a - 0.5) * 0.10;
    let green = smoothstep(0.68, 0.84, n.y + ragged) * smoothstep(0.35, 0.70, open);
    if green > 0.0 {
        let l = turf(p, n, dx, dy);
        let t = smoothstep(0.35, 0.75, green + (l.color.a - 0.5) * 0.35);
        let hem = mix(vec3f(0.050, 0.040, 0.022), vec3f(0.085, 0.092, 0.030), small.g);
        s.albedo = mix(mix(s.albedo, hem, smoothstep(0.0, 0.45, green) * 0.85), l.color.rgb, t);
        s.normal = normalize(mix(s.normal, bend(n, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), l.shape, 0.85), t));
        s.roughness = mix(s.roughness, l.shape.z, t);
        s.occlusion = mix(s.occlusion, l.shape.w, t);
        s.transmission = select(0.0, 0.34, t > 0.6);
    }
    s.occlusion *= mix(0.30, 1.0, open);
    return charred(s, p, foot, green);
}

/// Rock around the nest, whose floor many feet have covered with earth and sand.
fn den(p: vec3f, n: vec3f, dx: vec3f, dy: vec3f, open: f32) -> Surface {
    var s = rock(p, n, dx, dy);
    let foot = max(length(dx), length(dy));
    let rag = noises(p.xz * 1.3 + p.y * vec2f(0.4, 0.3), 13.0, foot).r - 0.5;
    let worn = smoothstep(0.80, 0.95, n.y + rag * 0.40);
    if worn > 0.0 {
        let l = read_layer(T_MUD, 3.0, p.xz, dx.xz, dy.xz);
        let dust = mix(vec3f(0.230, 0.150, 0.082), vec3f(0.430, 0.310, 0.185), noises(p.xz, 11.0, foot).g);
        let grain = brightness(l.color.rgb) / brightness(textureSampleLevel(ground_color, fine_repeat, p.xz, T_MUD, 20.0).rgb);
        let t = saturate((worn - 0.5 + (l.color.a - 0.5) * 0.6) * 2.5 + 0.5);
        s.albedo = mix(s.albedo, dust * mix(1.0, grain, 0.8), t);
        s.normal = normalize(mix(s.normal, bend(n, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), l.shape, 0.85), t));
        // The texture is that of wet mud, and this is dry.
        s.roughness = mix(s.roughness, max(l.shape.z, 0.90), t);
        s.occlusion = mix(s.occlusion, l.shape.w, t);
    }
    s.occlusion *= mix(0.30, 1.0, open);
    s.albedo *= mix(0.80, 1.0, open);
    return s;
}
