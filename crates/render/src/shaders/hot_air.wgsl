//use shared
// Where the air is hot because something burns in it or below it, for a small picture. Things behind it shimmer, see `show.wgsl`.

// How flames move and their distance, both times how much they cover, and that.
@group(1) @binding(0) var fire_map: texture_2d<f32>;
// How hot the air is, from 0 to 1, and the metres to it.
@group(1) @binding(1) var to: texture_storage_2d<rgba16float, write>;

// Metres that it stays hot above flames.
const RISES: f32 = 4.5;
const LOOKS: i32 = 12;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(to));
    if any(vec2f(id.xy) >= size) { return; }
    let uv = (vec2f(id.xy) + 0.5) / size;
    let room = vec2f(textureDimensions(fire_map));
    let drawn = ceil(g.size / f32(g.fire_step));
    var left = 1.0;
    var far = 0.0;
    var weight = 1e-6;
    for (var i = 0; i < LOOKS; i++) {
        // Close to this place first, and then in longer steps down, as far as the air over the nearest flames could reach.
        let down = square(f32(i) / f32(LOOKS - 1)) * 0.45;
        let at = uv + vec2f(0.0, down);
        if at.y > 1.0 { break; }
        let fire = textureSampleLevel(fire_map, smooth_clamp, min(at * drawn, drawn - 0.5) / room, 0.0);
        if fire.a < 0.02 { continue; }
        let metres = fire.z / fire.a;
        let above = down * g.size.y * metres / g.focal;
        let hot = saturate(fire.a * 1.5) * square(saturate(1.0 - above / RISES));
        left *= 1.0 - hot * 0.7;
        far += metres * hot;
        weight += hot;
    }
    textureStore(to, id.xy, vec4f(1.0 - left, far / weight, 0.0, 0.0));
}
