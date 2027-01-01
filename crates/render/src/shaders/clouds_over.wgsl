//use fullscreen
//use shared
// Lays the clouds over the picture.

@group(1) @binding(0) var clouds: texture_2d<f32>;
@group(1) @binding(1) var far_map: texture_2d<f32>;
@group(1) @binding(2) var depth_map: texture_depth_2d;

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    // Under water nobody sees them, and here they would lie in front of the water.
    if g.under > 0.0 { discard; }
    let depth = textureLoad(depth_map, vec2u(corner.position.xy), 0);
    let c = textureSampleLevel(clouds, smooth_clamp, corner.uv, 0.0);
    if depth > 0.0 {
        let solid = length(away(corner.uv, depth));
        if textureSampleLevel(far_map, sharp_clamp, corner.uv, 0.0).r > solid * 0.98 { discard; }
    }
    return c;
}
