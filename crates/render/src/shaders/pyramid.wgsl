//use shared
// The farthest depth of each square of pixels, in smaller and smaller pictures.

@group(1) @binding(0) var given: texture_2d<f32>;
@group(1) @binding(1) var to: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(to);
    if any(id.xy >= size) { return; }
    let source = textureDimensions(given);
    // Every pixel of the larger picture that touches this one, also at uneven sizes.
    let low = id.xy * source / size;
    let high = min(((id.xy + 1u) * source + size - 1u) / size, source);
    var least = 1.0;
    for (var y = low.y; y < high.y; y++) {
        for (var x = low.x; x < high.x; x++) {
            least = min(least, textureLoad(given, vec2u(x, y), 0).r);
        }
    }
    textureStore(to, id.xy, vec4f(least));
}
