//use cloud_body
// Shadows of the clouds, as they fall on the height of the sea.

@group(1) @binding(0) var cloud_map: texture_2d<f32>;
@group(1) @binding(1) var lumps: texture_3d<f32>;
@group(1) @binding(2) var to: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(to));
    let ground = (uv - 0.5) * 16000.0;
    let way = g.to_light / max(g.to_light.y, 0.08);
    var sum = 0.0;
    for (var i = 0; i < 8; i++) {
        let y = g.cloud_base + THICK * (f32(i) + 0.5) / 8.0;
        sum += max(cloud_at(vec3f(ground.x, 0.0, ground.y) + way * y, 0), 0.0);
    }
    // Thick clouds still let some light through.
    let left = exp(-sum * THICK / 8.0 * 0.013 * min(length(way), 2.5));
    textureStore(to, id.xy, vec4f(mix(0.16, 1.0, left), 0.0, 0.0, 0.0));
}
