//use shared
// The mean of each four pixels, for the smaller versions of the wave textures.

@group(1) @binding(0) var large: texture_2d_array<f32>;
@group(1) @binding(1) var small: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(small);
    if any(id.xy >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
    textureStore(small, id.xy, id.z, textureSampleLevel(large, smooth_clamp, uv, id.z, 0.0));
}
