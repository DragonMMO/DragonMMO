//use shared
// The air as a physical medium, after Sebastien Hillaire, "A Scalable and Production Ready Sky and
// Atmosphere Rendering Technique" (2020). Lengths are kilometres here.

const PLANET: f32 = 6360.0;
const AIR_TOP: f32 = 6460.0;
// Light of the sun above the air, in our units.
const SUN: vec3f = vec3f(20.0, 19.4, 18.6);
const MOON: vec3f = vec3f(0.030, 0.036, 0.046);
const RAYLEIGH: vec3f = vec3f(5.802e-3, 13.558e-3, 33.1e-3);
const MIE: f32 = 3.996e-3;
const MIE_ABSORBED: f32 = 4.40e-4;
const OZONE: vec3f = vec3f(0.650e-3, 1.881e-3, 0.085e-3);

struct Air {
    rayleigh: vec3f,
    mie: f32,
    // Morning mist lies low over the land.
    mist: f32,
    lost: vec3f,
}

fn air_at(height: f32, mist: f32) -> Air {
    // It goes on a little below the sea, so that rays that just miss it look like those that don't.
    let h = max(height, -0.15);
    let mie = exp(-h / 1.2) * g.haze;
    var air: Air;
    air.rayleigh = RAYLEIGH * exp(-h / 8.0);
    air.mie = MIE * mie;
    air.mist = mist;
    air.lost = air.rayleigh + air.mie + MIE_ABSORBED * mie + air.mist * 1.02
        + OZONE * max(1.0 - abs(h - 25.0) / 15.0, 0.0);
    return air;
}

fn rayleigh_phase(c: f32) -> f32 { return 3.0 / (16.0 * PI) * (1.0 + c * c); }

fn mie_phase(c: f32, k: f32) -> f32 {
    let k2 = k * k;
    return 3.0 / (8.0 * PI) * (1.0 - k2) * (1.0 + c * c) / ((2.0 + k2) * pow(max(1.0 + k2 - 2.0 * k * c, 1e-4), 1.5));
}

/// Distance to a ball around the middle of the planet, or less than 0.
fn to_ball(r: f32, up: f32, ball: f32) -> f32 {
    let d = r * r * (up * up - 1.0) + ball * ball;
    if d < 0.0 { return -1.0; }
    let near = -r * up - sqrt(d);
    let far = -r * up + sqrt(d);
    return select(near, far, near < 0.0);
}

fn transmittance_uv(r: f32, up: f32) -> vec2f {
    let whole = sqrt(AIR_TOP * AIR_TOP - PLANET * PLANET);
    let rho = sqrt(max(r * r - PLANET * PLANET, 0.0));
    let d = max(-r * up + sqrt(max(r * r * (up * up - 1.0) + AIR_TOP * AIR_TOP, 0.0)), 0.0);
    let least = AIR_TOP - r;
    let most = rho + whole;
    return vec2f((d - least) / (most - least), rho / whole);
}

fn scatter_uv(r: f32, up: f32) -> vec2f {
    let uv = vec2f(up * 0.5 + 0.5, (r - PLANET) / (AIR_TOP - PLANET));
    return (uv * 31.0 + 0.5) / 32.0;
}

// The view of the sky: around the horizon, and most detail near it.
fn sky_uv(way: vec3f, height: f32) -> vec2f {
    let r = PLANET + height;
    // Angle above the true horizon.
    let up = asin(clamp(way.y, -1.0, 1.0)) + horizon_dip(r);
    let most = select(PI * 0.5 - horizon_dip(r), PI * 0.5 + horizon_dip(r), up > 0.0);
    let v = 0.5 + 0.5 * sign(up) * sqrt(saturate(abs(up) / most));
    return vec2f(fract(atan2(way.x, -way.z) / (2.0 * PI)), (v * 127.0 + 0.5) / 128.0);
}

fn horizon_dip(r: f32) -> f32 { return acos(clamp(PLANET / r, -1.0, 1.0)); }

fn sky_way(uv: vec2f, height: f32) -> vec3f {
    let r = PLANET + height;
    let v = saturate((uv.y * 128.0 - 0.5) / 127.0) * 2.0 - 1.0;
    let most = select(PI * 0.5 - horizon_dip(r), PI * 0.5 + horizon_dip(r), v > 0.0);
    let up = sign(v) * v * v * most - horizon_dip(r);
    let around = uv.x * 2.0 * PI;
    return vec3f(sin(around) * cos(up), sin(up), -cos(around) * cos(up));
}

fn eye_height() -> f32 { return max(g.eye.y, 1.0) * 0.001; }
