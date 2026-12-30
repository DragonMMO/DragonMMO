//use sky
// Light that the air sends towards the eye. The file that uses this has the two maps.

struct Sent {
    light: vec3f,
    left: vec3f,
}

fn sunlight(r: f32, up: f32) -> vec3f {
    let ground = to_ball(r, up, PLANET);
    if ground >= 0.0 && up < 0.0 { return vec3f(0.0); }
    return textureSampleLevel(transmittance, smooth_clamp, transmittance_uv(r, up), 0.0).rgb;
}

/// Mist between two heights, on average.
fn mist_between(r: f32, s: f32) -> f32 {
    let a = clamp(min(r, s) - PLANET, -0.03, 2.0);
    let b = max(clamp(max(r, s) - PLANET, -0.03, 2.0), a + 0.0005);
    return g.mist * (exp(-a / 0.075) - exp(-b / 0.075)) * 0.075 / (b - a);
}

/// One step through the air. `lit` is how much of the direct light gets there.
fn air_step(p: vec3f, way: vec3f, step: f32, lit: f32, mist: f32) -> Sent {
    let air = air_at(length(p) - PLANET, mist);
    let r = max(length(p), PLANET + 0.001);
    var sum = vec3f(0.0);
    for (var i = 0; i < 2; i++) {
        let to = select(g.to_moon, g.to_sun, i == 0);
        let power = select(MOON, SUN, i == 0);
        let up = dot(p, to) / length(p);
        let c = dot(way, to);
        let direct = sunlight(r, up) * lit;
        let bounced = textureSampleLevel(scatter, smooth_clamp, scatter_uv(r, up), 0.0).rgb;
        sum += power * (direct * (air.rayleigh * rayleigh_phase(c) + air.mie * mie_phase(c, 0.8)
            + air.mist * (0.35 * mie_phase(c, 0.65) + 0.65 / (4.0 * PI)))
            + bounced * (air.rayleigh + air.mie + air.mist * 1.6));
    }
    let after = exp(-air.lost * step);
    return Sent(sum * (1.0 - after) / max(air.lost, vec3f(1e-7)), after);
}
