//use sky
// Light that bounced more than once in the air, for any height and angle of the sun.

@group(1) @binding(0) var transmittance: texture_2d<f32>;
@group(1) @binding(1) var to: texture_storage_2d<rgba16float, write>;

fn sunlight(r: f32, up: f32) -> vec3f {
    if to_ball(r, up, PLANET) >= 0.0 && up < 0.0 { return vec3f(0.0); }
    return textureSampleLevel(transmittance, smooth_clamp, transmittance_uv(r, up), 0.0).rgb;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let uv = vec2f(id.xy) / 31.0;
    let sun_up = uv.x * 2.0 - 1.0;
    let r = PLANET + 0.01 + uv.y * (AIR_TOP - PLANET - 0.02);
    let sun = vec3f(sqrt(max(1.0 - sun_up * sun_up, 0.0)), sun_up, 0.0);
    var light = vec3f(0.0);
    var share = vec3f(0.0);
    for (var i = 0; i < 64; i++) {
        // Even directions on a ball.
        let y = 1.0 - (f32(i) + 0.5) / 32.0;
        let turn = f32(i) * 2.399963;
        let flat = sqrt(1.0 - y * y);
        let way = vec3f(cos(turn) * flat, y, sin(turn) * flat);
        let ground = to_ball(r, way.y, PLANET);
        let hits = way.y < 0.0 && ground >= 0.0;
        let far = select(to_ball(r, way.y, AIR_TOP), ground, hits);
        var left = vec3f(1.0);
        for (var j = 0; j < 20; j++) {
            let t = (f32(j) + 0.5) / 20.0 * far;
            let step = far / 20.0;
            let p = vec3f(0.0, r, 0.0) + way * t;
            let here = length(p);
            let air = air_at(here - PLANET, 0.0);
            let lost = air.lost;
            let scattered = air.rayleigh + air.mie;
            let after = exp(-lost * step);
            let whole = (1.0 - after) / max(lost, vec3f(1e-7));
            light += left * whole * scattered * sunlight(here, dot(p, sun) / here) / (4.0 * PI) / 64.0;
            share += left * whole * scattered / 64.0;
            left *= after;
        }
        if hits {
            let p = vec3f(0.0, r, 0.0) + way * far;
            let up = dot(normalize(p), sun);
            light += left * sunlight(PLANET + 0.001, up) * max(up, 0.0) * 0.12 / PI / 64.0;
        }
    }
    textureStore(to, id.xy, vec4f(light / (1.0 - share), 1.0));
}
