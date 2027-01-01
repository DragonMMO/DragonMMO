//use shared
// Smooths the dark corners and the light in them without mixing near and far things, and with what they were before.

@group(1) @binding(0) var given: texture_2d<f32>;
@group(1) @binding(1) var depth_map: texture_2d<f32>;
@group(1) @binding(2) var old: texture_2d<f32>;
@group(1) @binding(3) var to: texture_storage_2d<rgba16float, write>;

// 1 if there is no last frame.
var<immediate> fresh: u32;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2i(textureDimensions(to));
    let at = vec2i(id.xy);
    if any(at >= size) { return; }
    let here = g.near / max(textureLoad(depth_map, at, 0).r, 1e-7);
    var sum = vec4f(0.0);
    var squares = vec4f(0.0);
    var weight = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let q = clamp(at + vec2i(x, y), vec2i(0), size - 1);
            let there = g.near / max(textureLoad(depth_map, q, 0).r, 1e-7);
            let w = exp(-abs(there - here) / here * 60.0) * exp(-f32(x * x + y * y) * 0.18);
            let c = textureLoad(given, q, 0);
            sum += c * w;
            squares += c * c * w;
            weight += w;
        }
    }
    var now = sum / max(weight, 1e-4);
    let uv = (vec2f(at) + 0.5) / vec2f(size);
    let still = vec4f(away(uv, g.near / here), 1.0);
    let q = uv - moved(g.steady * still, g.before * still);
    if fresh == 0u && all(q > vec2f(0.0)) && all(q < vec2f(1.0)) {
        // What was there before only counts as far as it could still be so.
        let wide = sqrt(max(squares / max(weight, 1e-4) - now * now, vec4f(0.0))) + vec4f(vec3f(0.02 * brightness(now.rgb)), 0.01);
        now = mix(clamp(textureSampleLevel(old, smooth_clamp, q, 0.0), now - wide, now + wide), now, 0.12);
    }
    textureStore(to, at, now);
}
