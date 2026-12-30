//use shared
// How high the shadow of mountains and far woods reaches at each place. A part of the map is done per frame.

@group(1) @binding(0) var to: texture_storage_2d<rg16float, write>;

struct Part { start: u32 }
var<immediate> rows: Part;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(to);
    let at = vec2u(id.x, id.y + rows.start);
    if any(at >= size) { return; }
    let p = (vec2f(at) + 0.5) / vec2f(size) * 2.0 * HALF_LAND - HALF_LAND;
    let flat = length(g.to_light.xz);
    let way = g.to_light.xz / max(flat, 1e-4);
    let rise = max(g.to_light.y, 0.002) / max(flat, 1e-4);
    let woods = shadow_reach();
    var highest = -1000.0;
    var soft = 1.0;
    var t = 6.0;
    let end = min(1000.0 / rise, 7000.0);
    for (var i = 0; i < 78 && t < end; i++) {
        let q = p + way * t;
        if any(abs(q) > vec2f(HALF_LAND)) { break; }
        let level = clamp(log2(t * 0.05), 0.0, 6.0);
        let canopy = textureSampleLevel(land_canopy, smooth_clamp, (q + HALF_LAND) / (2.0 * HALF_LAND), max(level - 1.0, 0.0)).rg;
        let trees = canopy.g * 64.0 * 0.85 * smoothstep(0.25, 0.65, canopy.r) * smoothstep(0.65 * woods, woods, t);
        let height = textureSampleLevel(land_height, smooth_clamp, land_uv(q), level).r * LAND_SPAN + LAND_LOW + trees - rise * t;
        if height > highest {
            highest = height;
            // The sun is half a degree wide.
            soft = 0.6 + t * 0.011;
        }
        t *= 1.085;
        t += 1.0;
    }
    textureStore(to, at, vec4f(highest, soft, 0.0, 0.0));
}
