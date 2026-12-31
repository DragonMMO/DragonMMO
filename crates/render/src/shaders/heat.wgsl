// The light of flames.

/// Light of hot soot. 0 to 1 is about 650 to 2000 K. Only three waves of it, as red, green and blue.
fn hot(heat: f32) -> vec3f {
    let kelvin = 650.0 + 1350.0 * clamp(heat, 0.0, 1.2);
    let wave = vec3f(0.612, 0.549, 0.465);
    let light = FLAME * vec3f(1.0, 0.62, 0.46) * pow(wave, vec3f(-5.0)) / (exp(vec3f(14388.0) / (wave * kelvin)) - 1.0);
    // The hottest parts look almost white, as on film.
    return mix(light, light.r * vec3f(0.95, 0.66, 0.40), 0.15 * smoothstep(0.75, 1.15, heat));
}

// How bright flames may get for eyes that are used to the dark. More would be a spot without a shape.
const DAZZLE: f32 = 0.25;

/// How much darker flames are drawn for such eyes.
fn dazzled(exposure: f32) -> f32 { return min(DAZZLE / max(exposure, 1e-4), 1.0); }

// How bright flames are, next to things in the sun.
const FLAME: f32 = 2.6e5;
