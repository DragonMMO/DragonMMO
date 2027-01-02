// What water does to light, seen from above and from below.

// What clear water takes and scatters per metre.
const TAKEN: vec3f = vec3f(0.36, 0.072, 0.050);
const SCATTERED: vec3f = vec3f(0.0014, 0.0042, 0.0102);
// What comes on top near land, where rivers and surf bring life and dust into the water.
const COASTAL: vec3f = vec3f(0.0011, 0.0052, 0.0050);

/// How high the water around the eye stands, or the sea if the eye isn't under water.
fn water_level() -> f32 { return select(0.0, g.eye.y + g.under, g.under > 0.0); }

/// How waves bundle the sun under water, `deep` metres down: a net of bright lines, and 1 on average.
fn bundled(p: vec3f, deep: f32, foot: f32) -> f32 {
    // Where this light came through the surface.
    let q = p.xz + g.to_light.xz / max(g.to_light.y, 0.25) * deep;
    let drift = noises(q * 0.5 - g.time * vec2f(0.10, 0.07), 5.9, foot).rg - 0.5;
    let a = noises(q + drift * 0.9 + g.time * vec2f(0.17, 0.11), 4.9, foot).r;
    let b = noises(vec2f(q.x * 0.6 + q.y * 0.8, q.y * 0.6 - q.x * 0.8) - g.time * vec2f(0.12, 0.16), 4.3, foot).g;
    // Deeper down the lines are wider and weaker.
    let net = exp(-abs(a - b) * 30.0 / (1.0 + deep * 0.16));
    let much = smoothstep(0.0, 0.5, deep) * exp(-deep * 0.10) * (1.0 - smoothstep(0.15, 0.6, foot)) * smoothstep(0.05, 0.35, g.to_light.y);
    return 1.0 + (net * 1.7 - 0.30) * much;
}

/// What is left of a colour behind that much water, and the light in the water itself.
fn through_water(color: vec3f, away: vec3f, noise: f32) -> vec3f {
    let far = max(length(away), 0.001);
    let way = away / far;
    // Lakes carry silt.
    let murky = vec3f(0.55, 0.50, 0.62) * smoothstep(0.3, 1.0, water_level());
    let sent = SCATTERED + COASTAL * 0.35 + murky * 0.010;
    let lost = TAKEN + sent * 2.0 + murky * 0.11;
    // Beams that waves cut out of the light. They show in the water near the eye.
    var beams = 0.0;
    let near = min(far, 30.0);
    for (var i = 0; i < 6; i++) {
        let p = g.eye + way * near * (f32(i) + noise) / 6.0;
        let q = p.xz + g.to_light.xz / max(g.to_light.y, 0.25) * (water_level() - p.y);
        beams += smoothstep(0.42, 0.66, noises(q + g.time * vec2f(0.20, 0.13), 13.0, 0.2).r) / 6.0;
    }
    let day = g.light * (0.25 + 0.75 * max(g.to_light.y, 0.0)) * exp(-lost * 0.85 * g.under) * mix(1.0, 0.55 + 1.1 * beams, exp(-g.under * 0.06));
    // It is brighter further up, so a look upwards gathers more.
    let fade = lost * (1.0 - 0.85 * way.y);
    return color * exp(-lost * far) + sent * 0.65 * day * (1.0 - exp(-fade * far)) / fade;
}
