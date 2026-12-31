//use fullscreen
//use shared
// Halves pictures of bare trees.

@group(1) @binding(0) var given: texture_2d<f32>;

@fragment
fn fragment(corner: Corner) -> @location(0) vec2f {
    return textureSampleLevel(given, smooth_clamp, corner.uv, 0.0).rg;
}
