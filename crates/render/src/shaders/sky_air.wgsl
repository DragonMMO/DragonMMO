//use sky_light
// The air between the eye and everything on the land, in slices that get thicker with distance.

@group(1) @binding(0) var transmittance: texture_2d<f32>;
@group(1) @binding(1) var scatter: texture_2d<f32>;
@group(1) @binding(2) var shade_map: texture_2d<f32>;
@group(1) @binding(3) var to: texture_storage_3d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(to);
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size.xy);
    let way = normalize(away(uv, 0.5));
    let reach = haze_reach(uv) * 0.001;
    let eye = vec3f(0.0, PLANET + eye_height(), 0.0);
    var light = vec3f(0.0);
    var left = vec3f(1.0);
    var last = 0.0;
    for (var k = 0u; k < size.z; k++) {
        let x = f32(k + 1u) / f32(size.z);
        let end = reach * x * x;
        // Two steps in each slice.
        for (var j = 0; j < 2; j++) {
            let t = mix(last, end, f32(j + 1) * 0.5);
            let start = mix(last, end, f32(j) * 0.5);
            let middle = (start + t) * 0.5;
            let p = g.eye + way * middle * 1000.0;
            // Mountains throw shadows into the haze.
            let shade = textureSampleLevel(shade_map, smooth_clamp, (p.xz + HALF_LAND) / (2.0 * HALF_LAND), 0.0).rg;
            let on = all(abs(p.xz) < vec2f(HALF_LAND));
            let lit = select(1.0, smoothstep(-shade.g, shade.g, p.y - shade.r), on);
            let sent = air_step(eye + way * middle, way, t - start, lit, mist_between(length(eye + way * start), length(eye + way * t)));
            light += left * sent.light;
            left *= sent.left;
        }
        last = end;
        textureStore(to, vec3u(id.xy, k), vec4f(light, dot(left, vec3f(1.0 / 3.0))));
    }
}
