//use fullscreen
//use sky
//use shadows
//use cloud_shadow
//use air
//use lamps
//use burnt
//use under
// Light on everything solid, the haze in front of it, and the sky behind it.

@group(1) @binding(0) var depth_map: texture_depth_2d;
@group(1) @binding(1) var color_map: texture_2d<f32>;
@group(1) @binding(2) var shape_map: texture_2d<f32>;
// Light from things nearby, and how much of the sky they leave.
@group(1) @binding(3) var corners: texture_2d<f32>;
@group(1) @binding(4) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(5) var shade_map: texture_2d_array<f32>;
@group(1) @binding(6) var cloud_shade: texture_2d<f32>;
@group(1) @binding(7) var sky: texture_2d<f32>;
@group(1) @binding(8) var air: texture_3d<f32>;
@group(1) @binding(9) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(10) var<storage, read> lamps: array<vec4f, 34>;
@group(1) @binding(11) var<storage, read> exposure: vec4f;
// How far it is at each pixel of `corners`, as depth.
@group(1) @binding(12) var half_depth: texture_2d<f32>;
// See `shafts.wgsl`.
@group(1) @binding(13) var shafts: texture_2d<f32>;

const TAPS: i32 = 8;
// How bright embers are, next to things in the sun.
const EMBER: f32 = 1.3;

/// Stars of one size: at most one in each cell of a grid around the eye.
fn stars_of(way: vec3f, cells: f32, share: f32, radius: f32, seed: u32) -> vec3f {
    let q = way * cells;
    let cell = floor(q);
    let key = bitcast<vec3u>(vec3i(cell)) + seed;
    let luck = random3(key);
    if luck.x > share { return vec3f(0.0); }
    let middle = random3(key + 77u) * 0.5 + 0.25;
    // For each bright star there are many faint ones.
    let light = min(0.022 / pow(luck.y + 0.004, 0.75), 1.4);
    let color = mix(vec3f(1.0, 0.80, 0.60), vec3f(0.68, 0.84, 1.0), luck.z);
    return color * light * smoothstep(radius, 0.0, distance(q - cell, middle));
}

/// The night sky turns with the hour around the pole.
fn stars(way: vec3f) -> vec3f {
    let turn = atan2(g.to_sun.x, g.to_sun.y);
    let c = cos(turn);
    let s = sin(turn);
    let q = vec3f(way.x * c - way.y * s, way.x * s + way.y * c, way.z);
    // The Milky Way: a band around the whole sky, brightest at its middle, with dust in front.
    let across = dot(q, vec3f(0.48, 0.60, 0.64));
    let along = atan2(dot(q, vec3f(0.80, -0.60, 0.0)), dot(q, vec3f(0.384, 0.512, -0.768)));
    let at = vec2f(along, across);
    let wide = noises(at, 2.0944, 0.0);
    let fine = noises(at + 0.37, 0.69813, 0.0);
    let core = 0.35 + 0.65 * exp(-along * along * 0.7);
    let bent = across + (wide.r - 0.5) * 0.16;
    let band = exp(-bent * bent * 38.0) * core;
    let dust = smoothstep(0.42, 0.72, wide.g * 0.5 + fine.r * 0.5 + 0.22 * exp(-bent * bent * 260.0));
    let glow = band * (0.45 + 0.9 * fine.g) * (1.0 - 0.80 * dust);
    var light = mix(vec3f(0.55, 0.68, 1.0), vec3f(1.0, 0.80, 0.62), core * core * 0.7) * glow * 0.036;
    light += stars_of(q, 75.0, 0.05, 0.13, 0u);
    light += stars_of(q, 170.0, 0.09 + 0.45 * glow, 0.22, 900u) * 0.55;
    return light;
}

/// Thin clouds of ice far above all others.
fn feathers(way: vec3f, behind: vec3f) -> vec3f {
    let t = (9000.0 - g.eye.y) / way.y;
    let p = g.eye.xz + way.xz * t + g.drift * 0.6;
    let foot = t * 0.0012 / max(way.y, 0.05);
    // The wind up there turns slowly from place to place. Only the widest waves of the noise may bend
    // the strands, because small ones would make them look like marble.
    let bent = p + (noises(p, 71000.0, 71000.0 / 10.0).rg - 0.5) * 21000.0;
    let along = dot(bent, vec2f(0.92, 0.39));
    let across = dot(bent, vec2f(-0.39, 0.92));
    // Soft patches, and fibres in them that get finer and longer.
    let place = noises(p + 8000.0, 67000.0, foot).r;
    let tuft = noises(vec2f(along * 0.45, across) + 3000.0, 19000.0, foot).g;
    let fibres = noises(vec2f(along * 0.16, across), 11000.0, foot).r * 0.55 + noises(vec2f(along * 0.10, across) + 700.0, 4700.0, foot).b * 0.45;
    let body = smoothstep(0.40, 0.86, tuft * 0.55 + place * 0.45 + (fibres - 0.5) * 0.42);
    let much = body * (0.45 + 0.75 * fibres) * smoothstep(0.015, 0.20, way.y) * 0.62;
    let c = dot(way, g.to_light);
    let sun = g.light * (0.105 + 0.14 * pow(saturate(c), 9.0)) * smoothstep(-0.04, 0.10, g.to_light.y);
    return mix(behind, sun + ambient_on(vec3f(0.0, 1.0, 0.0)) / PI * 0.42, much);
}

fn sky_at(way: vec3f) -> vec3f {
    let height = eye_height();
    var light = textureSampleLevel(sky, smooth_repeat, sky_uv(way, height), 0.0).rgb;
    if way.y > 0.015 { light = feathers(way, light); }
    if way.y > -0.02 {
        let up = max(way.y, 0.01);
        let left = exp(-RAYLEIGH * 8.0 / up * 0.9 - MIE * g.haze * 1.2 / up - g.mist * 0.075 * exp(-height / 0.075) / up);
        let near_sun = dot(way, g.to_sun);
        light += SUN * 42.0 * left * smoothstep(0.999955, 0.999972, near_sun);
        let near_moon = dot(way, g.to_moon);
        if near_moon > 0.99995 {
            // The side of the moon that faces the sun is bright.
            let out = (way - g.to_moon * near_moon) / 0.0096;
            let n = normalize(out - g.to_moon * sqrt(max(1.0 - dot(out, out), 0.0)));
            light += vec3f(1.2, 1.15, 1.05) * left * (saturate(dot(n, g.to_sun)) + 0.02) * smoothstep(0.99995, 0.999956, near_moon);
        }
        let dark = saturate(-g.to_sun.y * 6.0 + 0.1);
        if dark > 0.0 { light += stars(way) * left * dark; }
    }
    return light;
}

/// The four nearest pixels of the smaller picture, if they are as far away: light from around, and how open it is.
fn corner_shade(uv: vec2f, depth: f32) -> vec4f {
    let size = vec2f(textureDimensions(corners));
    let at = uv * size - 0.5;
    let low = floor(at);
    let f = at - low;
    var sum = vec4f(0.0);
    var weight = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2f(f32(i & 1), f32(i >> 1));
        let q = clamp(low + o, vec2f(0.0), size - 1.0);
        let c = textureLoad(corners, vec2u(q), 0);
        let near = abs(1.0 - depth / max(textureLoad(half_depth, vec2u(q), 0).r, 1e-7));
        let w = (1.0 - abs(o.x - f.x)) * (1.0 - abs(o.y - f.y)) * exp(-near * 40.0) + 1e-4;
        sum += c * w;
        weight += w;
    }
    return sum / weight;
}

/// What is left of the sun where things touch each other, which the maps are too coarse for: under claws, at the foot of
/// grass and between scales. Things are `thin` between leaves and blades. One of them takes little, and many take much.
fn touched(p: vec3f, n: vec3f, far: f32, pixel: vec2f, thin: bool) -> f32 {
    let fade = 1.0 - smoothstep(60.0, 140.0, far);
    if fade <= 0.0 { return 1.0; }
    let first = 0.004 + far * 0.0016;
    let reach = 0.16 + far * 0.016;
    let start = p + n * first;
    let begin = grain(pixel);
    var left = 1.0;
    for (var i = 0; i < 8; i++) {
        let t = square((f32(i) + begin) / 8.0) * reach + first;
        let q = g.clip * vec4f(start + g.to_light * t, 1.0);
        let uv = vec2f(q.x, -q.y) / q.w * 0.5 + 0.5;
        if q.w <= 0.0 || any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { break; }
        let deep = q.w - g.near / max(textureLoad(depth_map, vec2u(uv * g.size), 0), 1e-7);
        if deep > first * 0.4 && deep < 0.05 + t * 0.8 {
            let much = fade * (1.0 - square(t / (reach + first)));
            if !thin { return 1.0 - 0.68 * much; }
            left *= 1.0 - 0.24 * much;
        }
    }
    return left;
}

/// Takes the sun out of the air close to the eye where things keep it away.
fn shaded_air(light: vec3f, uv: vec2f, far: f32) -> vec3f {
    let open = textureSampleLevel(shafts, smooth_clamp, uv, 0.0).r;
    let near = through_air(vec3f(0.0), uv, min(far, SHAFTS));
    return max(light - near * (1.0 - open) * 0.8, light * 0.1);
}

/// How much light of fire gets to a place, from what the picture knows of things in between. Flames are large, so what is far
/// from the place only takes a part of it. Between leaves and blades things are `thin`, as in `touched`.
fn fire_reaches(p: vec3f, n: vec3f, way: vec3f, far: f32, pixel: vec2f, thin: bool) -> f32 {
    let eye_far = length(p);
    let first = eye_far * 0.004 + 0.02;
    let reach = min(far * 0.7, 4.0 + eye_far * 0.10);
    let start = p + n * first;
    var hides = 0.0;
    var left = 1.0;
    // The steps get longer on the way.
    let begin = grain(pixel);
    for (var i = 0; i < 10; i++) {
        let t = square((f32(i) + begin) / 10.0) * reach + first;
        let q = g.clip * vec4f(start + way * t, 1.0);
        let uv = vec2f(q.x, -q.y) / q.w * 0.5 + 0.5;
        if q.w <= 0.0 || any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { break; }
        let there = g.near / max(textureLoad(depth_map, vec2u(uv * g.size), 0), 1e-7);
        let deep = q.w - there;
        // What is far in front of the way has nothing to do with it.
        if deep > first * 0.5 && deep < 0.35 + t * 0.6 {
            let much = 1.0 - 0.75 * t / reach;
            hides = max(hides, much);
            left *= 1.0 - 0.22 * much;
        }
    }
    return select(1.0 - hides * 0.9, left, thin);
}

/// What a surface mirrors of the sky and of the land around it. Smooth ones show where the sky ends, and rough ones only from
/// which side the light comes. `open` says how much of it is in the way.
fn mirrored(n: vec3f, way: vec3f, rough: f32, open: f32) -> vec3f {
    let mirror = reflect(way, n);
    // Rough surfaces throw it back more towards where they face.
    let to = normalize(mix(mirror, n, rough * rough * 0.7));
    var light = ambient_on(to) / PI;
    if rough < 0.55 {
        let ahead = textureSampleLevel(sky, smooth_repeat, sky_uv(vec3f(to.x, abs(to.y), to.z), eye_height()), 0.0).rgb;
        let white = brightness(ahead) * vec3f(1.12, 1.08, 1.0) * 1.15;
        let above = mix(ahead, white, g.cloud_cover * 0.5);
        let land = ambient_on(vec3f(0.0, -1.0, 0.0)) / PI * 0.8;
        // The edge between them is as soft as the surface is rough.
        let soft = 0.06 + rough * 0.9;
        light = mix(mix(land, above, smoothstep(-soft, soft, to.y)), light, smoothstep(0.25, 0.55, rough));
    }
    // How much a surface of this kind gives back for all angles, after Karis.
    let nv = saturate(dot(n, -way));
    let r = rough * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let edge = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let much = 0.04 * (r.z - 1.04 * edge) + (r.w + 1.04 * edge);
    // Small dents hide what comes in flat.
    return light * max(much, 0.0) * saturate(pow(nv + open, exp2(-16.0 * rough - 1.0)) - 1.0 + open);
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    let pixel = vec2u(corner.position.xy);
    let depth = textureLoad(depth_map, pixel, 0);
    if depth == 0.0 {
        let way = normalize(away(corner.uv, 0.5));
        if g.under > 0.0 { return vec4f(through_water(vec3f(0.0), way * 1000.0, grain(corner.position.xy)), 1.0); }
        return vec4f(shaded_air(sky_at(way), corner.uv, SHAFTS) + glow_along(way, 400.0), 1.0);
    }
    let p = away(corner.uv, depth);
    let far = length(p);
    let way = p / far;
    let c = textureLoad(color_map, pixel, 0);
    let s = textureLoad(shape_map, pixel, 0);
    let n = unpack_direction(s.xy * 2.0 - 1.0);
    let world = p + g.eye;

    // How open the place is: small dents, corners in the picture, and leaves above.
    let above = max(world.y - land_at(world.xz), 0.0);
    let woods = land_woods(world.xz, 0.0);
    // Where trees have thinned out, the ground stands for their crowns.
    let left = thinned(detail_far(p), g.trees);
    let under = leaves_above(woods, above) * left;
    let top = p + vec3f(0.0, max(woods.high - above, 0.0) * (1.0 - left), 0.0);
    let shade = corner_shade(corner.uv, depth);
    // Leaves know themselves how deep in the crown they are.
    let open = min(c.a, shade.a) * (1.0 - select(0.62, 0.30, s.w > 0.1 && s.w <= 0.9) * under);

    let clouds = cloud_shadow(world);
    let skin = s.w > 0.9;
    let leaf = s.w > 0.1 && !skin;
    let nl = dot(n, g.to_light);
    // Leaves hang at all angles. Where one can't see single ones any more, a crown has one direction, but is no smooth
    // surface that mirrors the sun and the sky. It scatters both to all sides instead, still without colour.
    let crown = select(0.0, smoothstep(0.008, 0.045, far / g.focal) * smoothstep(1.0, 3.0, above), leaf);
    let gloss = 1.0 - 0.86 * crown;
    // What a leaf mirrors is mostly other leaves, and the sky only at the edge of a crown.
    let sees = mix(1.0, 0.78 * saturate(open * 1.5 - 0.2), select(0.0, smoothstep(0.5, 2.0, above), leaf));
    // Light gets into the skin of a wing on the side of the sun. Behind it, the wing would be in its own shadow.
    let sunny = select(n, -n, skin && nl < 0.0);
    var direct = sun_on(top, sunny, leaf, corner.position.xy, TAPS) * clouds;
    if direct > 0.01 && (nl > 0.0 || leaf) { direct *= touched(p, sunny, far, corner.position.xy, leaf); }
    let deep = water_level() - world.y;
    if deep > 0.0 && direct > 0.01 { direct *= bundled(world, deep, far / g.focal); }
    var light = g.light * direct * saturate(nl) / PI * mix(1.0, c.a, 0.35);
    var result = c.rgb * light;
    if s.w > 0.1 {
        // Leaves glow when the light is behind them, and the skin of wings glows red.
        let tint = select(vec3f(1.25, 1.12, 0.45), vec3f(1.55, 0.62, 0.22), skin);
        let behind = pow(saturate(dot(way, g.to_light)), 5.0);
        // Leaves hang at all angles, but skin is flat, so light that only grazes it hardly gets in. Where it is flattest,
        // a shadow map can't tell the two sides of the skin apart, so nothing may be left of it there.
        let enters = select(1.0, abs(nl) * smoothstep(0.0, 0.3, abs(nl)), skin);
        let through = s.w * enters * (1.25 * saturate(-nl * 0.7 + 0.50) + 1.4 * behind);
        result += c.rgb * tint * g.light * direct * through / PI * c.a;
    }
    result += g.light * direct * shine(n, -way, g.to_light, s.z) * c.a * gloss;

    // Light of the sky. Light also bounces between bright surfaces, so their corners are less dark.
    let bounced = max(vec3f(open), ((open * (2.0404 * c.rgb - 0.3324) - (4.7951 * c.rgb - 0.6417)) * open + (2.7552 * c.rgb + 0.6903)) * open);
    let around = ambient_on(n) * mix(vec3f(1.0), vec3f(0.95, 1.0, 0.72), under);
    result += c.rgb * around / PI * mix(vec3f(open), bounced, 0.5);
    result += crown * 0.015 * (around * open * sees + g.light * direct * 0.6) / PI;
    // What things nearby send is in their own colour. Leaves get theirs below.
    result += c.rgb * shade.rgb * select(1.0, 0.5, leaf);
    if leaf {
        // Light from the sky and from leaves around, which goes through many of them.
        let within = ambient_on(-n) * 0.5 * open;
        // The sun's light is green after the first leaf and then gets far, so no crown is black inside.
        let green = vec3f(0.50, 0.75, 0.20) * g.light * clouds * saturate(g.to_light.y + 0.1) * 0.27 * mix(open, 1.0, 0.45);
        // Between needles it finds gaps, though each needle lets little through.
        result += c.rgb * (within + green) / PI * mix(s.w, 0.50, 0.6);
    }
    // Fire.
    var glow = glow_on(world, n);
    // Only where one could see it, next to all other light.
    let shows = glow.all.r * 0.10 / max(max(result.r, result.g), 1e-6);
    if shows > 0.05 {
        let clear = mix(1.0, fire_reaches(p, n, glow.way, glow.far, corner.position.xy, leaf), smoothstep(0.05, 0.25, shows));
        glow.front *= clear;
        glow.behind *= mix(1.0, clear, 0.5);
        glow.all *= clear;
    }
    var fire = c.rgb * glow.front / PI * mix(1.0, open, 0.6);
    if s.w > 0.1 {
        // Light of fire is red already, so blood takes less of it.
        let tint = select(vec3f(1.25, 1.12, 0.45), vec3f(1.15, 0.80, 0.50), skin);
        fire += c.rgb * tint * glow.behind * s.w / PI * c.a;
    }
    fire += glow.all * shine(n, -way, glow.way, max(s.z, 0.25)) * open * 0.7;
    result += bearable(fire, exposure.x);
    // What still glows where it burned.
    if lamps[0].w > 0.0 && above < 0.8 && distance(world, lamps[0].xyz) < lamps[0].w {
        let glows = burnt_at(world.xz, 0.0).glow;
        if glows > 0.01 {
            // In thin cracks and few places, and stronger where the wind blows on it.
            let at = world.xz + world.y * vec2f(0.5, 0.3);
            let places = noises(at.yx, 9.1, far / g.focal);
            let near = noises(at.yx, 2.3, far / g.focal);
            let bits = noises(at + (near.rg - 0.5) * 1.7, 0.83, far / g.focal);
            let breath = noises(world.xz - g.wind * g.time * 0.5, 7.7, 0.0).g;
            let crack = 1.0 - smoothstep(0.004, 0.030, abs(bits.r - 0.5) + abs(bits.g - 0.5) * 0.22);
            // The last ones are small and dim.
            let much = glows * glows * smoothstep(0.38, 0.56, near.b) * saturate(crack + smoothstep(0.80 - 0.14 * glows, 0.90 - 0.08 * glows, bits.b)) * smoothstep(0.42, 0.70, places.r * 0.65 + breath * 0.35 + glows * 0.12);
            result += mix(vec3f(0.9, 0.09, 0.008), vec3f(1.6, 0.46, 0.06), much) * much * EMBER;
        }
    }
    result += mirrored(n, way, s.z, open) * gloss * sees;

    if g.under > 0.0 { return vec4f(through_water(result, p, grain(corner.position.xy)), 1.0); }
    return vec4f(shaded_air(through_air(result, corner.uv, far), corner.uv, far) + glow_along(way, min(far, 400.0)), 1.0);
}
