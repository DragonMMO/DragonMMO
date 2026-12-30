//use shared
// Smooths the dark corners without mixing near and far things.

@group(1) @binding(0) var given: texture_2d<f32>;
@group(1) @binding(1) var to: texture_storage_2d<rg16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2i(textureDimensions(to));
    let at = vec2i(id.xy);
    if any(at >= size) { return; }
    let here = textureLoad(given, at, 0).rg;
    var sum = 0.0;
    var weight = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let c = textureLoad(given, clamp(at + vec2i(x, y), vec2i(0), size - 1), 0).rg;
            let w = exp(-abs(c.g - here.g) / here.g * 60.0) * exp(-f32(x * x + y * y) * 0.18);
            sum += c.r * w;
            weight += w;
        }
    }
    textureStore(to, at, vec4f(sum / max(weight, 1e-4), here.g, 0.0, 0.0));
}
