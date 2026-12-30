//use shared
// Halves a picture smoothly.

@group(1) @binding(0) var given: texture_2d<f32>;
@group(1) @binding(1) var to: texture_storage_2d<rgba16float, write>;

var<immediate> first: u32;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(to);
    if any(id.xy >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
    let t = 1.0 / vec2f(textureDimensions(given));
    var sum = vec4f(0.0);
    for (var i = 0; i < 13; i++) {
        var o: vec2f;
        var w: f32;
        if i < 4 {
            o = vec2f(f32(i & 1) * 2.0 - 1.0, f32(i >> 1) * 2.0 - 1.0);
            w = 0.125;
        } else {
            let j = i - 4;
            o = vec2f(f32(j % 3) - 1.0, f32(j / 3) - 1.0) * 2.0;
            let edges = u32(o.x != 0.0) + u32(o.y != 0.0);
            w = array<f32, 3>(0.125, 0.0625, 0.03125)[edges];
        }
        let c = min(textureSampleLevel(given, smooth_clamp, uv + o * t, 0.0).rgb, vec3f(200.0));
        // Single bright pixels would sparkle.
        let calm = select(1.0, 1.0 / (1.0 + brightness(c)), first == 1u);
        sum += vec4f(c, 1.0) * w * calm;
    }
    textureStore(to, id.xy, vec4f(sum.rgb / sum.a, 1.0));
}
