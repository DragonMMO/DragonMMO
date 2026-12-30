//use shared
// Adds the glow of a smaller picture to a larger one.

@group(1) @binding(0) var small: texture_2d<f32>;
@group(1) @binding(1) var large: texture_2d<f32>;
@group(1) @binding(2) var to: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(to);
    if any(id.xy >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
    let t = 1.0 / vec2f(textureDimensions(small));
    var sum = vec3f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            sum += textureSampleLevel(small, smooth_clamp, uv + vec2f(f32(x), f32(y)) * t, 0.0).rgb * w;
        }
    }
    textureStore(to, id.xy, vec4f(mix(textureLoad(large, id.xy, 0).rgb, sum, 0.62), 1.0));
}
