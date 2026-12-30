//use shared
// How much of the sun gets to a point. The file that uses this has the maps.

struct Lit {
    // Trees, rocks and land nearby, and mountains.
    direct: f32,
    clouds: f32,
}

fn cloud_shadow(p: vec3f) -> f32 {
    // Along the light to the height of the sea, where the map is.
    let q = p.xz - g.to_light.xz / max(g.to_light.y, 0.08) * p.y;
    let uv = q / 16000.0 + 0.5;
    let edge = smoothstep(0.5, 0.42, max(abs(uv.x - 0.5), abs(uv.y - 0.5)));
    return mix(1.0, textureSampleLevel(cloud_shade, smooth_clamp, uv, 0.0).r, edge);
}

fn mountain_shadow(p: vec3f) -> f32 {
    if any(abs(p.xz) > vec2f(HALF_LAND)) { return 1.0; }
    let shade = textureSampleLevel(shade_map, smooth_clamp, (p.xz + HALF_LAND) / (2.0 * HALF_LAND), 0.0).rg;
    return smoothstep(-shade.g, shade.g, p.y - shade.r);
}

/// `p` is relative to the eye and `n` is the way the surface faces. Leaves shade each other, so in the
/// coarse maps they get less room to their own shadow.
fn sun_on(p: vec3f, n: vec3f, leaf: bool, pixel: vec2f, taps: i32) -> f32 {
    let far = length(p);
    let noise = grain(pixel);
    var lit = mountain_shadow(p + g.eye);
    if lit <= 0.0 { return 0.0; }
    var which = 4;
    var at = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        // Steep light needs more room between a surface and its shadow.
        let slope = sqrt(saturate(1.0 - square(dot(n, g.to_light))));
        let room = select(1.0, select(0.9, 0.35, i > 1), leaf);
        let q = p + n * room * g.shadow_texel[i] * (0.6 + 1.6 * slope);
        let clip = g.shadow_clip[i] * vec4f(q, 1.0);
        let edge = max(abs(clip.x), abs(clip.y));
        // The seam between two maps is spread by noise.
        if edge < 0.985 - 0.08 * noise && clip.z > 0.0 {
            which = i;
            at = vec3f(clip.xy * vec2f(0.5, -0.5) + 0.5, clip.z);
            break;
        }
    }
    if which == 4 { return lit * leaves_far(p + g.eye); }
    let texel = 1.0 / g.shadow_size;
    let turn = noise * 2.0 * PI;
    let metres = g.shadow_texel[which] * g.shadow_size;
    // The farther away what throws the shadow, the softer its edge.
    var wide = texel * 1.3;
    if which < 2 {
        var sum = 0.0;
        var count = 0.0;
        let search = 0.35 / metres;
        for (var i = 0; i < 5; i++) {
            let r = sqrt((f32(i) + 0.5) / 5.0) * search;
            let a = f32(i) * 2.399963 + turn;
            let depth = textureSampleLevel(shadow_maps, sharp_clamp, at.xy + vec2f(cos(a), sin(a)) * r, which, 0i);
            if depth > at.z {
                sum += depth;
                count += 1.0;
            }
        }
        if count == 0.0 { return lit; }
        let gap = (sum / count - at.z) * g.shadow_depth[which];
        wide = clamp(gap * 0.011 / metres, texel * 1.1, 0.9 / metres);
    }
    var open = 0.0;
    for (var i = 0; i < taps; i++) {
        let r = sqrt((f32(i) + 0.5) / f32(taps)) * wide;
        let a = f32(i) * 2.399963 + turn;
        open += textureSampleCompareLevel(shadow_maps, compare, at.xy + vec2f(cos(a), sin(a)) * r, which, at.z);
    }
    return lit * open / f32(taps);
}

/// Beyond the shadow maps, the map of the woods stands in for the shadows of trees.
fn leaves_far(p: vec3f) -> f32 {
    if any(abs(p.xz) > vec2f(HALF_LAND)) { return 1.0; }
    let above = max(p.y - land_at(p.xz), 0.0);
    let q = p.xz + g.to_light.xz / max(g.to_light.y, 0.2) * 6.0;
    let canopy = textureSampleLevel(land_canopy, smooth_clamp, (q + HALF_LAND) / (2.0 * HALF_LAND), 0.0).rg;
    return 1.0 - canopy.r * 0.75 * saturate(1.0 - above / max(canopy.g * 64.0, 1.0));
}
