//use shared
// Colours and wind of meadows. The land and single blades both take them from here, so nobody sees
// where the blades end.

/// The colour of a meadow seen as a whole. A pixel covers `foot` metres.
fn meadow_color(p: vec3f, foot: f32) -> vec3f {
    let wide = noises(p.xz, 610.0, foot);
    let near = noises(p.xz, 71.0, foot);
    let dry = smoothstep(0.36, 0.74, wide.r * 0.60 + near.g * 0.40);
    let lush = smoothstep(0.42, 0.80, wide.g * 0.6 + near.r * 0.4);
    var color = mix(vec3f(0.092, 0.135, 0.026), vec3f(0.210, 0.178, 0.058), dry);
    color = mix(color, vec3f(0.044, 0.100, 0.024), lush * (1.0 - dry * 0.7));
    // Short, brown turf on the heights.
    let high = smoothstep(330.0, 720.0, p.y + 160.0 * (wide.b - 0.5));
    color = mix(color, vec3f(0.135, 0.120, 0.052), high * 0.75);
    // Fresh, yellowish green where it is short.
    color = mix(color, vec3f(0.128, 0.158, 0.034), 0.75 * lawn_at(p.xz));
    return color * (0.82 + 0.36 * near.b);
}

/// Drifts of flowers: their colour, and which share of the ground they cover.
fn flowers(p: vec2f, foot: f32) -> vec4f {
    let region = noises(p + 1900.0, 830.0, 1.0);
    let drift = noises(p + 370.0, 137.0, foot);
    let small = noises(p, 19.0, foot);
    let place = region.g * 5.99;
    let which = u32(place);
    // Nothing blooms where one kind changes to another.
    let alone = smoothstep(0.0, 0.12, 0.5 - abs(fract(place) - 0.5));
    let share = smoothstep(0.44, 0.76, drift.r * 0.70 + small.g * 0.30) * smoothstep(0.22, 0.42, region.b) * alone;
    var colors = array<vec3f, 6>(
        vec3f(0.42, 0.13, 0.58),
        vec3f(0.80, 0.56, 0.04),
        vec3f(0.74, 0.74, 0.66),
        vec3f(0.28, 0.20, 0.70),
        vec3f(0.72, 0.055, 0.035),
        vec3f(0.78, 0.26, 0.42),
    );
    return vec4f(colors[which], share * (1.0 - lawn_at(p)));
}

/// How strong the wind is here right now, from 0 to 1. Gusts run over the land like waves.
fn gust_at(p: vec2f, foot: f32, time: f32) -> f32 {
    let speed = length(g.wind);
    let way = g.wind / max(speed, 0.01);
    let along = dot(p, way) - time * (3.0 + speed * 1.1);
    let across = dot(p, vec2f(-way.y, way.x));
    let wave = noises(vec2f(along, across * 0.45), 210.0, foot);
    let calm = 1.0 - exp(-speed * 0.22);
    return saturate(0.5 + (wave.r * 0.55 + wave.b * 0.45 - 0.5) * 1.7 * calm);
}

fn gust(p: vec2f, foot: f32) -> f32 {
    return gust_at(p, foot, g.time);
}
