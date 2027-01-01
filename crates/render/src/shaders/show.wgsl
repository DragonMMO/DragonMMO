//use fullscreen
//use shared
// The last step: glow, exposure, and the range of light that a screen can show.

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var glow: texture_2d<f32>;
@group(1) @binding(2) var<storage, read> exposure: vec4f;
// How hot the air is and the metres to it, see `hot_air.wgsl`. One empty pixel without a fire.
@group(1) @binding(3) var hot_air: texture_2d<f32>;
@group(1) @binding(4) var depth_map: texture_depth_2d;

/// Bends each channel like film: a soft foot, a straight middle, and a long shoulder.
fn film(x: vec3f) -> vec3f {
    let a = x * (x * 2.42 + 0.085);
    let b = x * (x * 2.36 + 0.66) + 0.155;
    return a / b;
}

fn seen(at: vec2f) -> vec3f { return textureSampleLevel(picture, smooth_clamp, at / g.output, 0.0).rgb; }

/// Pixels that hot air moves what is behind it to the side, because it bends light.
fn shimmer(uv: vec2f) -> vec2f {
    let hot = textureSampleLevel(hot_air, smooth_clamp, uv, 0.0).rg;
    if hot.r < 0.01 { return vec2f(0.0); }
    let far = hot.g;
    let behind = g.near / max(textureLoad(depth_map, vec2u(uv * g.size), 0), 1e-7) - far;
    if behind <= 0.0 { return vec2f(0.0); }
    // Metres on a wall that stands where the air is hot. Swirls rise.
    let p = (uv - 0.5) * g.size / g.focal * far;
    let rise = vec2f(0.0, g.time * 2.6);
    let large = noises(p * vec2f(1.0, 0.55) + rise, 5.3, far / g.focal).rg;
    let small = noises(p * vec2f(1.0, 0.55) + rise * 1.4 + large * 0.8, 1.9, far / g.focal).ba;
    // About three thousandths of the way, and less for what is right behind it.
    let bends = (large + small - 1.0) * 0.0042 * hot.r * smoothstep(0.0, 12.0, behind);
    return bends * g.focal * g.output.y / g.size.y;
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    let at = corner.position.xy + shimmer(corner.uv);
    var c = seen(at);
    // A little sharper, but never beyond what is around.
    let a = seen(at + vec2f(1.0, 0.0));
    let b = seen(at - vec2f(1.0, 0.0));
    let d = seen(at + vec2f(0.0, 1.0));
    let e = seen(at - vec2f(0.0, 1.0));
    let low = min(c, min(min(a, b), min(d, e)));
    let high = max(c, max(max(a, b), max(d, e)));
    // What is soft needs more of it than edges that are clear already.
    let contrast = (brightness(high) - brightness(low)) / max(brightness(high) + brightness(low), 1e-5);
    c = clamp(c + (c - (a + b + d + e) * 0.25) * mix(0.85, 0.30, smoothstep(0.04, 0.45, contrast)), low, high);
    // Light spreads in the eye, and one sees more of that in the dark.
    c = mix(c, textureSampleLevel(glow, smooth_clamp, corner.uv, 0.0).rgb, mix(0.055, 0.095, smoothstep(0.5, 6.0, exposure.x)));
    // In the dark, eyes see hardly any colour but blue. Only fire has light with so much red.
    let used = smoothstep(4.0, 9.0, exposure.x) * smoothstep(2.8, 1.0, log(c.r / max(c.b, 1e-6) + 1e-3));
    c *= exposure.x;
    let night = smoothstep(-0.12, -0.26, g.to_sun.y) * (1.0 - smoothstep(0.25, 1.5, brightness(c))) * used;
    c = mix(c, brightness(c) * vec3f(0.60, 0.93, 1.75), 0.50 * night);
    // Very bright colours turn white, as on film.
    let light = brightness(c);
    c = mix(c, vec3f(light), 0.35 * smoothstep(1.0, 14.0, light));
    // Warmer, with a little more contrast and colour.
    c *= vec3f(1.05, 1.01, 0.90);
    let gray = brightness(c);
    c = max(mix(vec3f(gray), c, 1.10), vec3f(0.0)) * pow(max(gray, 1e-5) / 0.18, 0.13);
    c = film(c * 0.90);
    // Noise hides the steps between colours. It is as large as one of them, and the screen's curve makes those much smaller
    // in the dark than in the light.
    let steps = max(2.275 * pow(c, vec3f(0.5833)), vec3f(1.0 / 12.92)) / 255.0;
    c = max(c + (grain(corner.position.xy) - 0.5) * steps, vec3f(0.0));
    return vec4f(c, 1.0);
}
