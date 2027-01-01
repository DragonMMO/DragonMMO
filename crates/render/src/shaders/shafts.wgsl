//use shadows
// How much of the air close to the eye the sun gets to, between trees and under dragons. Done at half the size of the picture.
// The air itself is in `sky_air.wgsl`, which only knows mountains and clouds.

@group(1) @binding(0) var depth_map: texture_2d<f32>;
@group(1) @binding(1) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(2) var shade_map: texture_2d_array<f32>;
@group(1) @binding(3) var to: texture_storage_2d<r16float, write>;

const STEPS: i32 = 14;

fn lit_at(p: vec3f) -> f32 {
    for (var i = 0; i < 4; i++) {
        let clip = g.shadow_clip[i] * vec4f(p, 1.0);
        if max(abs(clip.x), abs(clip.y)) < 0.98 && clip.z > 0.0 {
            return textureSampleCompareLevel(shadow_maps, compare, (clip.xy * vec2f(0.5, -0.5) + 0.5) * g.shadow_part, i, clip.z);
        }
    }
    return 1.0;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(to));
    if any(vec2f(id.xy) >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / size;
    let way = normalize(away(uv, 0.5));
    let depth = textureLoad(depth_map, id.xy, 0).r;
    let end = min(length(away(uv, max(depth, 1e-7))), SHAFTS);
    let begin = grain(vec2f(id.xy));
    var sum = 0.0;
    for (var i = 0; i < STEPS; i++) { sum += lit_at(way * end * (f32(i) + begin) / f32(STEPS)); }
    textureStore(to, id.xy, vec4f(sum / f32(STEPS), 0.0, 0.0, 0.0));
}
