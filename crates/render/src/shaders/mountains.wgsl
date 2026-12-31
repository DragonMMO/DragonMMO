//use shared
// The shadow of mountains and far woods. The file that uses this has their map.

/// Up to which height it reaches at a place, and how many metres its edge is soft.
fn mountains(p: vec2f) -> vec2f {
    // A fine map around the camera, and a coarse one for the rest of the world.
    let off = abs(p - g.eye.xz - g.focus.xz);
    let coarse = saturate((max(off.x, off.y) - 3300.0) / 400.0);
    var shade = vec2f(0.0);
    if coarse < 1.0 { shade += (1.0 - coarse) * textureSampleLevel(shade_map, smooth_repeat, p / 8192.0, 0, 0.0).rg; }
    if coarse > 0.0 { shade += coarse * textureSampleLevel(shade_map, smooth_repeat, p / 32768.0, 1, 0.0).rg; }
    return shade;
}

fn mountain_shadow(p: vec3f) -> f32 {
    if !land_has(p.xz, 0.0) { return 1.0; }
    let shade = mountains(p.xz);
    return smoothstep(-shade.g, shade.g, p.y - shade.r);
}
