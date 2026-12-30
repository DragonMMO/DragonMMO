//use sky_light
// The whole sky around the eye.

@group(1) @binding(0) var transmittance: texture_2d<f32>;
@group(1) @binding(1) var scatter: texture_2d<f32>;
@group(1) @binding(2) var to: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(to));
    let height = eye_height();
    let way = sky_way(uv, height);
    let eye = vec3f(0.0, PLANET + height, 0.0);
    let ground = to_ball(eye.y, way.y, PLANET);
    let hits = way.y < 0.0 && ground >= 0.0;
    let far = select(to_ball(eye.y, way.y, AIR_TOP), ground, hits);
    var light = vec3f(0.0);
    var left = vec3f(1.0);
    var last = 0.0;
    for (var i = 1; i <= 40; i++) {
        let x = f32(i) / 40.0;
        let t = far * x * x * x;
        let sent = air_step(eye + way * (last + t) * 0.5, way, t - last, 1.0, mist_between(length(eye + way * last), length(eye + way * t)));
        light += left * sent.light;
        left *= sent.left;
        last = t;
    }
    // Light that is scattered many times in the thick air at the horizon stays bluer than the two maps
    // can tell.
    let thick = (1.0 - left.b) * smoothstep(0.12, 0.45, g.to_sun.y);
    light *= mix(vec3f(1.0), vec3f(0.90, 0.985, 1.12), thick);
    textureStore(to, id.xy, vec4f(light, 1.0));
}
