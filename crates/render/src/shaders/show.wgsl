//use fullscreen
//use shared
// The last step: glow, exposure, and the range of light that a screen can show.

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var glow: texture_2d<f32>;
@group(1) @binding(2) var<storage, read> exposure: vec4f;

/// Bends each channel like film: a soft foot, a straight middle, and a long shoulder.
fn film(x: vec3f) -> vec3f {
    let a = x * (x * 2.42 + 0.085);
    let b = x * (x * 2.36 + 0.66) + 0.155;
    return a / b;
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    let at = vec2i(corner.position.xy);
    let last = vec2i(textureDimensions(picture)) - 1;
    var c = textureLoad(picture, at, 0).rgb;
    // A little sharper, but never beyond what is around.
    let a = textureLoad(picture, clamp(at + vec2i(1, 0), vec2i(0), last), 0).rgb;
    let b = textureLoad(picture, clamp(at - vec2i(1, 0), vec2i(0), last), 0).rgb;
    let d = textureLoad(picture, clamp(at + vec2i(0, 1), vec2i(0), last), 0).rgb;
    let e = textureLoad(picture, clamp(at - vec2i(0, 1), vec2i(0), last), 0).rgb;
    let low = min(c, min(min(a, b), min(d, e)));
    let high = max(c, max(max(a, b), max(d, e)));
    c = clamp(c + (c - (a + b + d + e) * 0.25) * 0.35, low, high);
    c = mix(c, textureSampleLevel(glow, smooth_clamp, corner.uv, 0.0).rgb, 0.055);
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
    // Noise hides the steps between colours in the sky.
    c += (grain(corner.position.xy) - 0.5) / 255.0;
    return vec4f(c, 1.0);
}
