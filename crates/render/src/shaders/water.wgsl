//use sky
//use shadows
//use cloud_shadow
//use air
//use lamps
//use rings
//use under
// Sea, lake and rivers, drawn over the finished light of everything solid.

@group(1) @binding(0) var behind: texture_2d<f32>;
@group(1) @binding(1) var depth_map: texture_depth_2d;
@group(1) @binding(2) var shift: texture_2d_array<f32>;
@group(1) @binding(3) var slope: texture_2d_array<f32>;
@group(1) @binding(4) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(5) var shade_map: texture_2d_array<f32>;
@group(1) @binding(6) var cloud_shade: texture_2d<f32>;
@group(1) @binding(7) var sky: texture_2d<f32>;
@group(1) @binding(8) var air: texture_3d<f32>;
@group(1) @binding(9) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(10) var cloud_map: texture_2d<f32>;
@group(1) @binding(11) var<storage, read> lamps: array<vec4f, 34>;

// The layer of the ground textures with foam.
const T_FOAM = 13;
// What a lake scatters on each metre, next to `SCATTERED` of the sea: less blue, because more lives in it.
const LAKE: vec3f = vec3f(0.0011, 0.0031, 0.0043);
const METRES = array<f32, 3>(211.0, 37.0, 6.7);
// How steep the waves are that are too small for the last square, as a mean square.
const SMALLEST: f32 = 0.004;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) away: vec3f,
    // The place before waves moved it, which textures stick to.
    @location(1) rest: vec2f,
    // Metres per second to the east and south.
    @location(2) flow: vec2f,
    // How much of the waves is left, metres that a stream falls per metre, and 1 for the sea.
    @location(3) kind: vec3f,
    // Where it is across falling water, seconds on the way, metres fallen, and how much of it falls.
    @location(4) sheet: vec4f,
    // Metres from the middle of a stream, and from its spring, and how much of the water belongs to the lake.
    @location(5) run: vec3f,
}

struct Square {
    @location(0) corner: vec2f,
    @location(1) step: f32,
    @location(2) fade: vec2f,
}

/// Waves get smaller where it is shallow, and there are none on land.
fn deep(p: vec2f) -> f32 {
    if !land_has(p, 0.0) { return 60.0; }
    return max(-land_at(p), 0.0);
}

struct Surf {
    // Metres that the surface stands higher, and how that rises to the east and south.
    high: f32,
    tilt: vec2f,
    // The share of the surface with foam on it.
    foam: f32,
    // Metres to the east and south that foam is drawn back behind each wave.
    drawn: vec2f,
    // Metres of water that run up the beach there, or many where none do.
    thin: f32,
}

/// Waves that roll towards a flat beach, break, and run up on it. They get slower and closer to each
/// other where it is shallow: one that comes from the depth `d` over ground that rises by `s` needs
/// 2 sqrt(d / 9.81) / s seconds.
fn surf(p: vec2f) -> Surf {
    var s = Surf(0.0, vec2f(0.0), 0.0, vec2f(0.0), 1.0);
    let ground = land_at(p);
    if ground < -4.5 || ground > 1.2 || !land_has(p, 0.0) { return s; }
    let down = land_slope(p, 3.0);
    let flat = smoothstep(0.17, 0.07, length(down));
    if flat <= 0.0 { return s; }
    // Small bumps would show in the waves.
    let d = max(-land_smooth(p, 2.6), 0.0);
    let phase = 3.6 * sqrt(d + 0.02) + g.time / 8.0 + value_noise(p / 75.0) * 1.1;
    let f = fract(phase);
    // No wave is as high everywhere. Its front already belongs to it.
    let k = floor(phase + 0.12);
    let much = smoothstep(0.12, 0.62, value_noise(p / 31.0 + k * 7.31)) * flat;
    // Steep in front of the crest, and long behind it.
    let front = saturate((f - 0.88) / 0.12);
    let shape = max(front * front * (3.0 - 2.0 * front), exp(-f * 7.0));
    let tall = min(0.62 * d, 0.62) * smoothstep(3.8, 1.9, d) * (0.25 + 0.75 * much);
    s.high = tall * shape;
    let rise = select(-7.0 * exp(-f * 7.0), 50.0 * front * (1.0 - front), front > 0.0);
    s.tilt = down * tall * rise * 1.8 / sqrt(d + 0.05) * 1.4;
    // The last of it runs up the beach and back.
    let swash = 0.30 * (0.35 + 0.65 * much) * smoothstep(0.0, 0.22, f) * smoothstep(0.87, 0.30, f) - 0.04;
    s.high += swash * smoothstep(0.7, 0.0, d) * flat;
    s.thin = mix(1.0, s.high - ground, flat);
    // The triangles are too coarse for the edge of the water. They reach a little farther, and each
    // pixel finds the edge itself.
    s.high += 0.07 * smoothstep(0.5, 0.0, d) * flat;
    // White where the wave breaks, and torn behind it until the next one comes.
    let broken = smoothstep(2.9, 1.5, d) * (0.15 + 0.85 * much) * flat;
    s.foam = broken * max(smoothstep(0.90, 0.99, f), 0.80 * exp(-square(f * 4.2)) + 0.36 * exp(-f * 2.4));
    s.drawn = down / max(length(down), 0.01) * f * 3.5;
    return s;
}

fn moved_by_waves(p: vec2f, step: f32, much: f32) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0; i < 2; i++) {
        let level = max(log2(step * 128.0 / METRES[i]), 0.0);
        if level > 5.0 { continue; }
        sum += textureSampleLevel(shift, smooth_repeat, p / METRES[i], i, level).xyz * (1.0 - smoothstep(3.0, 5.0, level));
    }
    return sum * much;
}

@vertex
fn sea(@builtin(vertex_index) i: u32, square: Square) -> Seen {
    let grid = vec2f(f32(i % 65u), f32(i / 65u));
    var p = square.corner + grid * square.step;
    let flat = (p - g.eye_cell.xz) - g.eye_rest.xz - g.focus.xz;
    let far = length(vec3f(flat.x, g.eye.y + g.focus.y, flat.y));
    p -= fract(grid * 0.5) * 2.0 * square.step * saturate((far - square.fade.x) / (square.fade.y - square.fade.x));
    let below = deep(p);
    let much = mix(0.10, 1.0, smoothstep(0.0, 9.0, below)) * smoothstep(0.0, 0.5, below);
    let wave = moved_by_waves(p, square.step, much);
    // The planet is round, so the sea ends at a horizon.
    let round = square_of(max(far - 7000.0, 0.0)) / (2.0 * PLANET * 1000.0);
    let rolling = surf(p).high * saturate(1.5 - square.step / 8.0);
    var seen: Seen;
    seen.away = from_eye(vec3f(p.x, 0.0, p.y)) + wave + vec3f(0.0, rolling - round, 0.0);
    seen.clip = g.clip * vec4f(seen.away, 1.0);
    seen.rest = p;
    seen.flow = vec2f(0.0);
    seen.kind = vec3f(much, 0.0, 1.0);
    seen.sheet = vec4f(0.0);
    seen.run = vec3f(0.0);
    return seen;
}

fn square_of(x: f32) -> f32 { return x * x; }

@vertex
fn fresh(@location(0) p: vec3f, @location(1) flow: vec2f, @location(2) run: vec4f, @location(3) sheet: vec4f) -> Seen {
    var seen: Seen;
    seen.away = from_eye(p);
    seen.clip = g.clip * vec4f(seen.away, 1.0);
    seen.rest = p.xz;
    seen.flow = flow;
    seen.kind = vec3f(0.13, run.x, 0.0);
    seen.sheet = sheet;
    seen.run = run.yzw;
    return seen;
}

/// Steps in the bed of a stream, `size` metres one after the other. They go across it, but never straight. Gives how much
/// foam there is, and how steep the water is next to the whole stream: it slides over each edge, and lies calm behind it.
fn steps(at: vec2f, size: f32, foot: f32) -> vec2f {
    let p = at / size;
    let bend = (value_noise(vec2f(p.x * 1.2, p.y * 0.45) + size * 11.0) - 0.5) * 1.5 + (value_noise(p * 3.1 + 5.0) - 0.5) * 0.3;
    let place = p.y + bend;
    let luck = random3(vec3u(bitcast<u32>(i32(floor(place))), u32(size * 10.0), 3u));
    let after = fract(place);
    let long = 0.30 + 0.60 * luck.x;
    let foam = smoothstep(0.0, max(0.07, 1.5 * foot / size), after) * smoothstep(long, 0.3 * long, after) * (0.5 + 0.5 * luck.y);
    let steep = 0.45 + 1.9 * (smoothstep(0.80, 1.0, after) + smoothstep(0.14, 0.0, after));
    return mix(vec2f(foam, steep), vec2f(0.33, 1.0), smoothstep(0.15, 0.5, foot / size));
}

/// Strands that run along with the water, from 0 to 1.
fn strands_at(across: f32, t: f32, foot: f32) -> f32 {
    return value_noise(vec2f(across * 1.3 + 40.0, t * 0.8)) * 0.40
        + mix(value_noise(vec2f(across * 3.7 + 90.0, t * 1.7)), 0.5, smoothstep(0.10, 0.35, foot)) * 0.35
        + mix(value_noise(vec2f(across * 9.0 + 20.0, t * 3.5)), 0.5, smoothstep(0.04, 0.14, foot)) * 0.25;
}

struct Brook {
    // The share that is white.
    white: f32,
    // How steep the surface is right here.
    fall: f32,
}

/// Water that runs down over stones: foam below each step, clear water before the next one.
fn brook(at: vec2f, fall: f32, foot: f32) -> Brook {
    let brisk = smoothstep(0.03, 0.22, fall);
    if brisk <= 0.0 { return Brook(0.0, fall); }
    let large = steps(at, 3.7, foot);
    let small = steps(at + 7.0, 1.45, foot);
    let foam = max(large.x, small.x * 0.8);
    return Brook(saturate(brisk * (0.05 + 0.80 * foam) + 0.30 * smoothstep(0.3, 1.2, fall)), fall * mix(large.y, small.y, 0.35));
}

struct Written {
    @location(0) light: vec4f,
    @location(1) motion: vec2f,
}

/// Follows a mirrored ray through the picture. Gives the colour, and how sure it is.
fn mirrored(p: vec3f, way: vec3f, noise: f32) -> vec4f {
    var t = 0.0;
    var step = 0.012 * length(p) + 0.25;
    var last = 0.0;
    for (var i = 0; i < 22; i++) {
        last = t;
        t += step * (0.6 + 0.8 * noise);
        step *= 1.32;
        let clip = g.clip * vec4f(p + way * t, 1.0);
        let uv = clip.xy / clip.w * vec2f(0.5, -0.5) + 0.5;
        if clip.w < 0.0 || any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { break; }
        let there = g.near / max(textureLoad(depth_map, vec2u(uv * g.size), 0), 1e-7);
        // Beyond everything solid there is only sky.
        if there < clip.w && there < 60000.0 {
            if clip.w - there > (t - last) * 2.5 + 0.6 { continue; }
            // Between the last two steps, more exactly.
            var low = last;
            var high = t;
            for (var j = 0; j < 5; j++) {
                let middle = (low + high) * 0.5;
                let c = g.clip * vec4f(p + way * middle, 1.0);
                let q = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
                if g.near / max(textureLoad(depth_map, vec2u(q * g.size), 0), 1e-7) < c.w { high = middle; } else { low = middle; }
            }
            let c = g.clip * vec4f(p + way * high, 1.0);
            let q = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
            let edge = min(min(q.x, 1.0 - q.x), min(q.y, 1.0 - q.y));
            return vec4f(textureSampleLevel(behind, smooth_clamp, q, 0.0).rgb, smoothstep(0.0, 0.06, edge));
        }
    }
    return vec4f(0.0);
}

/// The sky in the mirror of the water, with a rough guess of its clouds.
fn sky_mirrored(world: vec3f, way: vec3f, far: f32) -> vec3f {
    let w = normalize(vec3f(way.x, max(way.y, 0.015), way.z));
    var light = textureSampleLevel(sky, smooth_repeat, sky_uv(w, eye_height()), 0.0).rgb;
    let t = (g.cloud_base + 250.0 - world.y) / max(w.y, 0.03);
    let q = world.xz + w.xz * t;
    let cover = textureSampleLevel(cloud_map, smooth_repeat, q / 16000.0 + 0.5, 1.0).r;
    let white = ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.9 + g.light * 0.055;
    // Near the horizon waves mix clouds and sky, so no streaks may show.
    return mix(light, white, mix(smoothstep(0.25, 0.8, cover), 0.35, max(smoothstep(2500.0, 9000.0, t), smoothstep(200.0, 1800.0, far))) * 0.75 * exp(-t / 14000.0));
}

/// What a mirrored ray meets outside the picture: the land from the map, in plain colours. The last
/// number is 0 if there is only sky.
fn land_mirrored(world: vec3f, way: vec3f, noise: f32) -> vec4f {
    var t = 8.0;
    for (var i = 0; i < 13; i++) {
        let q = world + way * t;
        if q.y > 1100.0 || !land_has(q.xz, 0.0) { break; }
        let level = clamp(log2(t * 0.02), 0.0, 6.0);
        let trees = land_woods(q.xz, level);
        let land = land_near(q.xz, level);
        let high = land + trees.cover * trees.high * 0.75;
        if land > 0.5 && q.y < high {
            let slope = land_slope(q.xz, level);
            let n = vec3f(slope.x, sqrt(max(1.0 - dot(slope, slope), 0.0)), slope.y);
            let bare = mix(vec3f(0.10, 0.12, 0.04), vec3f(0.24, 0.22, 0.18), smoothstep(0.80, 0.62, n.y));
            let color = mix(bare, vec3f(0.035, 0.055, 0.016), saturate(trees.cover * 1.4));
            let light = g.light * saturate(dot(n, g.to_light)) * cloud_shadow(q) + ambient_on(n);
            // Ridges end softly.
            return vec4f(color * light / PI, smoothstep(0.0, 6.0 + t * 0.03, high - q.y + 0.02 * t));
        }
        t *= 1.5 + 0.14 * noise;
    }
    return vec4f(0.0);
}

@fragment
fn fragment(seen: Seen, @builtin(front_facing) front: bool) -> Written {
    let far = length(seen.away);
    let way = seen.away / far;
    let world = seen.away + g.eye;
    let screen = seen.clip.xy / g.size;
    let is_sea = seen.kind.z > 0.5;

    // Slopes of all sizes of waves. What is too small to see makes the surface rough instead.
    let dx = dpdx(seen.rest);
    let dy = dpdy(seen.rest);
    var tilt = vec2f(0.0);
    var rough = 0.0;
    var folded = 1.0;
    var wild = 0.5;
    // How much more light gets through a wave, because it bundles that.
    var lens = 0.0;
    var beach = Surf(0.0, vec2f(0.0), 0.0, vec2f(0.0), 1.0);
    let foot = max(length(dx), length(dy));
    let down = seen.flow / max(length(seen.flow), 1e-3);
    var stream = Brook(0.0, 0.0);
    let lake = seen.run.z;
    if is_sea {
        // Gusts roughen the sea in patches, which show from high up.
        let gusts = noises(seen.rest - g.wind * g.time * 0.8, 1700.0, max(length(dx), length(dy)));
        wild = mix(smoothstep(0.25, 0.75, gusts.r * 0.6 + gusts.b * 0.4), 0.5, smoothstep(1500.0, 7000.0, far));
        let strength = array<f32, 3>(seen.kind.x * (0.80 + 0.35 * wild), seen.kind.x * (0.60 + 0.75 * wild), (0.45 + 0.55 * seen.kind.x) * (0.45 + 0.95 * wild));
        for (var i = 0; i < 3; i++) {
            let s = textureSampleGrad(slope, fine_repeat, seen.rest / METRES[i], i, dx / METRES[i], dy / METRES[i]);
            tilt += s.xy * strength[i];
            rough += max(s.z - dot(s.xy, s.xy), 0.0) * square(strength[i]);
            folded = min(folded, 1.0 + (s.a - 1.0) * strength[i]);
        }
        // Ripples that the wind makes on top of them: the smallest square once more, smaller and turned.
        let p = vec2f(seen.rest.x * 0.829 - seen.rest.y * 0.559, seen.rest.x * 0.559 + seen.rest.y * 0.829) / 1.83;
        let px = vec2f(dx.x * 0.829 - dx.y * 0.559, dx.x * 0.559 + dx.y * 0.829) / 1.83;
        let py = vec2f(dy.x * 0.829 - dy.y * 0.559, dy.x * 0.559 + dy.y * 0.829) / 1.83;
        let s = textureSampleGrad(slope, fine_repeat, p, 2, px, py);
        let much = strength[2] * 0.62;
        tilt += vec2f(s.x * 0.829 + s.y * 0.559, s.y * 0.829 - s.x * 0.559) * much;
        rough += max(s.z - dot(s.xy, s.xy), 0.0) * square(much) + SMALLEST * (0.5 + wild);
        if far < 6000.0 { beach = surf(seen.rest); }
        // From behind nobody sees the front of a wave. Where the surface would turn away, it only leans as far as the eye can
        // see, or it would be a bright line that mirrors the sky.
        let leans = dot(beach.tilt, -way.xz);
        let room = 0.55 * max(-way.y, 0.0) - dot(tilt, -way.xz);
        tilt += beach.tilt * select(1.0, saturate(room / max(leans, 1e-4)), leans > 0.0);
    } else {
        // Ripples ride on the current. Two copies take turns, so they never stretch.
        let pace = length(seen.flow);
        var lively = 0.10 + min(pace * 0.16, 0.5) + smoothstep(0.07, 0.40, seen.kind.y) * 0.6;
        // Gusts roughen a lake in patches that drift over it, and between them it is a mirror.
        let gusts = noises(seen.rest - g.wind * g.time * 0.5, 230.0, foot);
        let blown = smoothstep(0.42, 0.68, gusts.r * 0.6 + noises(seen.rest - g.wind * g.time * 0.7, 61.0, foot).b * 0.4);
        lively *= mix(1.0, mix(0.55, 2.8, blown), lake);
        for (var i = 0; i < 2; i++) {
            let age = fract(g.time * 0.35 + f32(i) * 0.5);
            let p = seen.rest - seen.flow * (age - 0.5) / 0.35 + f32(i) * 3.1;
            let much = (1.0 - abs(age * 2.0 - 1.0)) * lively;
            let s = textureSampleGrad(slope, fine_repeat, p / 6.7, 2, dx / 6.7, dy / 6.7)
                + textureSampleGrad(slope, fine_repeat, p / 17.0, 1, dx / 17.0, dy / 17.0) * 0.5;
            tilt += s.xy * much;
            rough += max(s.z - dot(s.xy, s.xy), 0.0) * much * much;
        }
        let ring = ringed(seen.rest, foot);
        tilt += ring.xy;
        lens = ring.z;
        stream = brook(seen.run.xy, seen.kind.y, foot);
    }
    let waves = normalize(vec3f(-tilt.x, 1.0, -tilt.y));
    tilt -= down * min(stream.fall, 1.5);
    var n = normalize(vec3f(-tilt.x, 1.0, -tilt.y));
    // Rivers fall and turn, so their sides say nothing. What counts is where the eye is.
    let above = select(g.under <= 0.0, front, is_sea);
    if !above { n = -n; }
    // A wave that faces away from the eye can't be seen.
    let facing = dot(n, -way);
    if facing < 0.02 { n = normalize(n - way * (0.02 - facing)); }
    let nv = max(dot(n, -way), 0.02);

    // What is under the surface, bent by the waves.
    let straight = textureLoad(depth_map, vec2u(seen.clip.xy), 0);
    let gap = g.near / max(straight, 1e-7) - seen.clip.w;
    let bent = clamp(screen + waves.xz * vec2f(1.0, -1.0) * 0.32 * saturate(gap * 0.4) / (1.0 + far * 0.08) * vec2f(g.size.y / g.size.x, 1.0), vec2f(0.001), vec2f(0.999));
    var uv = bent;
    var depth = textureLoad(depth_map, vec2u(bent * g.size), 0);
    if g.near / max(depth, 1e-7) < seen.clip.w {
        uv = screen;
        depth = straight;
    }
    let under = away(uv, max(depth, 1e-7));
    let thick = select(length(under - seen.away), 1e4, depth == 0.0);
    var below = textureSampleLevel(behind, smooth_clamp, uv, 0.0).rgb;
    let lit = sun_on(seen.away, vec3f(0.0, 1.0, 0.0), false, seen.clip.xy, 4) * cloud_shadow(world);
    let sun = g.light * lit;
    let up = ambient_on(vec3f(0.0, 1.0, 0.0));
    // Light spreads sideways in water, so shadows on it stay pale.
    let glow = mix(sun, g.light, 0.22) * max(g.to_light.y, 0.0) + up;
    var result: vec3f;
    if above {
        // Rivers carry silt, and it sinks in a lake.
        let murky = select(vec3f(0.55, 0.50, 0.62) * (1.0 - 0.50 * lake), vec3f(0.0), is_sea);
        let coast = select(0.0, exp(-deep(world.xz) / 16.0), is_sea && far < 12000.0);
        let sent = mix(SCATTERED, LAKE, lake) + COASTAL * coast;
        let lost = TAKEN + sent * 2.0 + murky * 0.35;
        // Light has to get down there first.
        let height = max(seen.away.y - under.y, 0.0);
        let left = exp(-lost * (thick + min(height, 200.0) * 0.8));
        let scattered = sent * mix(vec3f(0.80, 0.86, 0.96), vec3f(1.3, 1.16, 1.05), wild) + murky * mix(0.022, 0.012, lake);
        // Crests glow when the sun stands behind them.
        let crest = 1.0 + 2.5 * pow(saturate(dot(way, g.to_light)), 4.0) * saturate(world.y * 0.6 + 0.2) * f32(is_sea);
        let body = glow * scattered / lost * 0.36 * crest * (1.0 - exp(-lost * thick * 1.8));
        // Where little water runs fast over stones, one sees how dark they are when they are wet.
        below *= mix(1.0, 0.42, smoothstep(0.06, 0.40, stream.fall));
        below = (below * left + body) * (1.0 + clamp(1.7 * lens, -0.5, 0.9));
        let mirror = 0.02 + 0.98 * pow(1.0 - nv, 5.0) / (1.0 + 6.0 * sqrt(rough));
        var r = reflect(way, n);
        r.y = abs(r.y);
        var shown = sky_mirrored(world, r, far);
        if mirror > 0.03 && far < 15000.0 {
            let noise = grain(seen.clip.xy);
            let near = mirrored(seen.away, r, noise);
            if near.a < 1.0 && mirror > 0.07 {
                let land = land_mirrored(world, r, noise);
                shown = mix(shown, land.rgb, land.a);
            }
            shown = mix(shown, near.rgb, near.a);
        }
        result = mix(below, shown, mirror);
        // No eye sees how bright the middle of the sun's path is, but where it ends and its colour. So it gets there gently.
        let path = glint(n, -way, g.to_light, 0.0006 + rough * 0.5);
        let most = mix(0.3, 5.0, smoothstep(0.05, 0.40, g.to_light.y));
        result += sun * most * (1.0 - exp(-path / most));
        // Fire over the water: its picture in the waves, and what it lights in the water.
        let fire = glow_on(world, vec3f(0.0, 1.0, 0.0));
        result += fire.all * min(glint(n, -way, fire.way, 0.02 + rough * 0.5), 6.0);
        result += fire.front * SCATTERED / lost * 0.36 * (1.0 - exp(-lost * thick * 1.8));
    } else {
        // From below: a round window to the sky, and a mirror of the deep around it.
        let window = smoothstep(0.60, 0.72, nv);
        result = mix(glow * SCATTERED / (TAKEN + SCATTERED * 2.0) * 0.30, below, window * 0.9);
    }

    // White water: on breaking crests, along the shore and where rivers fall. This is the share that
    // is white, and a texture decides where.
    var white = 0.0;
    if is_sea {
        white = smoothstep(0.55, 0.05, folded) * 0.75;
        white = max(white, beach.foam);
        // The planet bends the far sea down, which is no beach.
        let land_deep = deep(world.xz) + max(world.y, -4.0);
        // A seam of bubbles at the edge.
        white = max(white, smoothstep(0.055, 0.010, beach.thin) * 0.80 * smoothstep(3000.0, 300.0, far));
        // Surf breaks at the foot of cliffs and stacks.
        if far < 5000.0 && land_deep < 45.0 {
            var rock = 0.0;
            for (var i = 0; i < 6; i++) {
                let a = f32(i) * 1.0472;
                let reach = select(5.0, 11.0, (i & 1) == 1);
                rock += smoothstep(-6.0, 2.0, land_at(world.xz + vec2f(cos(a), sin(a)) * reach)) / 6.0;
            }
            // Beaches have their own waves.
            let slope = land_slope(world.xz, 3.0);
            let surge = 0.55 + 0.45 * sin(g.time * 0.7 + noises(world.xz, 160.0, 1.0).g * 14.0);
            let lace = noises(seen.rest + g.time * 0.35, 26.0, 0.2);
            white = max(white, smoothstep(0.08, 0.75, rock * (0.7 + 0.6 * surge)) * smoothstep(0.30, 0.62, lace.r * 0.6 + lace.b * 0.4 + rock * 0.35) * smoothstep(0.07, 0.17, length(slope)));
        }
    } else {
        white = stream.white + smoothstep(0.10, 0.0, thick) * 0.25 * smoothstep(1.2, 3.0, length(seen.flow));
    }
    white *= 1.0 - smoothstep(900.0, 4000.0, far) * 0.5;
    let foam = (sun * max(g.to_light.y, 0.1) + up) / PI * 0.72;
    if white > 0.004 && !is_sea {
        // It runs along with the water, and the water never jumps back.
        let t = seen.sheet.y - g.time;
        let at = vec2f(seen.run.x, t * 2.2);
        let ax = dpdx(at);
        let ay = dpdy(at);
        let bubbles = textureSampleGrad(ground_color, fine_repeat, at / 4.3, T_FOAM, ax / 4.3, ay / 4.3).a;
        let field = bubbles * 0.42 + strands_at(seen.run.x, t, foot) * 0.58;
        let bare = mix(0.74, 0.26, white);
        let much = smoothstep(bare - 0.10, bare + 0.10, field);
        let covered = mix(much, white, smoothstep(0.3, 1.2, foot));
        result = mix(result, foam * vec3f(0.42, 0.74, 0.78), saturate(white * 1.1) * 0.35 * smoothstep(0.1, 1.4, thick));
        // Each strand has a side to the light.
        let n = normalize(vec3f(down.x * stream.fall, 1.0, down.y * stream.fall));
        let lights = (sun * max(dot(n, g.to_light), 0.1) + up) / PI;
        let thickness = saturate((field - bare) * 2.6 + 0.15);
        result = mix(result, lights * mix(vec3f(0.24, 0.28, 0.30), vec3f(0.66), thickness), covered);
    } else if white > 0.004 {
        // Two sizes of the same foam slide over each other, so it never looks printed.
        let at = seen.rest + beach.drawn;
        let q = vec2f(at.x * 0.8 - at.y * 0.6, at.x * 0.6 + at.y * 0.8) + g.time * vec2f(0.11, 0.07);
        let a = textureSampleGrad(ground_color, fine_repeat, at / 7.0, T_FOAM, dx / 7.0, dy / 7.0).a;
        let b = textureSampleGrad(ground_color, fine_repeat, q / 19.0, T_FOAM, dx / 19.0, dy / 19.0).a;
        let lace = a * 0.62 + b * 0.38;
        let bare = 1.0 - white;
        let soft = 0.05 + 0.10 * white;
        let much = smoothstep(bare * 0.86 + 0.07 - soft, bare * 0.86 + 0.07 + soft, lace);
        // Too far to see bubbles, the same share is white everywhere.
        let covered = mix(much, white, smoothstep(0.12, 0.9, foot));
        // Air under the surface makes water milky before foam closes over it.
        result = mix(result, foam * vec3f(0.42, 0.74, 0.78), saturate(white * 1.1) * 0.45 * smoothstep(0.1, 1.4, thick));
        let thickness = saturate((lace - bare * 0.9) * 2.2);
        result = mix(result, foam * mix(0.80, 1.16, thickness), saturate(covered));
    }

    // Falling water tears into strands, which get longer the faster it is.
    var closed = 1.0;
    let fine = max(fwidth(seen.sheet.x) * 5.0, fwidth(seen.sheet.y) * 1.6);
    if seen.sheet.w > 0.0 {
        let x = seen.sheet.x;
        let t = seen.sheet.y - g.time;
        var strands = value_noise(vec2f(x * 2.1 + 40.0, t * 0.9)) * 0.42;
        strands += mix(value_noise(vec2f(x * 6.3 + 90.0, t * 1.7)), 0.5, smoothstep(0.4, 1.2, fine)) * 0.34;
        strands += mix(value_noise(vec2f(x * 17.0 + 20.0, t * 3.3)), 0.5, smoothstep(0.15, 0.45, fine)) * 0.24;
        let torn = 0.24 + 0.17 * smoothstep(3.0, 60.0, seen.sheet.z);
        closed = mix(1.0, smoothstep(torn, torn + 0.34, strands + 0.14 - 0.50 * x * x * x * x), seen.sheet.w);
        let back = 1.0 + 1.2 * pow(saturate(dot(way, g.to_light)), 3.0);
        result = mix(result, foam * back * mix(vec3f(0.50, 0.58, 0.68), vec3f(1.35), smoothstep(0.30, 0.72, strands)), seen.sheet.w);
        if closed < 0.04 { discard; }
    }

    // Thin at the edge, so it doesn't end in a hard line.
    let edge = smoothstep(0.0, select(0.10, 0.02, beach.thin < 0.5), gap) * closed * smoothstep(0.0, 0.004, beach.thin);
    result = select(through_air(result, screen, far), through_water(result, seen.away, grain(seen.clip.xy)), g.under > 0.0);
    // Beyond the last slice of the air there is more of it, up to the horizon. It takes blue first.
    let beyond = max(far - haze_reach(screen), 0.0) * 0.001;
    if beyond > 0.0 && g.under <= 0.0 {
        let edge = 0.002 - horizon_dip(PLANET + eye_height());
        let horizon = textureSampleLevel(sky, smooth_repeat, sky_uv(normalize(vec3f(way.x, max(way.y, edge), way.z)), eye_height()), 0.0).rgb;
        result = mix(horizon, result, exp(-beyond * (RAYLEIGH * 1.1 + MIE * g.haze + 0.004)));
    }
    result = mix(textureLoad(behind, vec2u(seen.clip.xy), 0).rgb, result, edge);
    let still = vec4f(seen.away, 1.0);
    return Written(vec4f(result, 1.0), moved(g.steady * still, g.before * still));
}

/// The mirrored sun, spread by all waves that are too small to see.
fn glint(n: vec3f, v: vec3f, l: vec3f, spread: f32) -> f32 {
    let h = normalize(v + l);
    let nh = saturate(dot(n, h));
    let nl = saturate(dot(n, l));
    let a = clamp(spread, 0.0006, 0.3);
    let c = nh * nh;
    let d = exp((c - 1.0) / (a * max(c, 1e-3))) / (PI * a * c * c);
    let f = 0.02 + 0.98 * pow(1.0 - saturate(dot(v, h)), 5.0);
    return d * f / max(4.0 * max(dot(n, v), 0.08), 0.08) * smoothstep(0.0, 0.05, nl);
}
