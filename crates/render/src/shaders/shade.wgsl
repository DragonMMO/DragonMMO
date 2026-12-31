//use shared
// How high the shadow of mountains and far woods reaches at each place, on a map around the camera and on one of the
// whole world. A part of one of them is done per frame.

@group(1) @binding(0) var to: texture_storage_2d_array<rg16float, write>;

struct Part {
    // The north-western corner in points, counted from the middle of the world.
    corner: vec2i,
    start: u32,
    map: u32,
}
var<immediate> rows: Part;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2i(textureDimensions(to));
    let at = vec2i(id.xy) + vec2i(0, i32(rows.start));
    if any(at >= size) { return; }
    // Each point of the world has its own place on the map, wherever the camera is.
    let point = rows.corner + ((at - rows.corner) & (size - 1));
    let p = (vec2f(point) + 0.5) * select(16.0, 4.0, rows.map == 0u);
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
        if !land_has(q, 0.0) { break; }
        let level = clamp(log2(t * 0.05), 0.0, 6.0);
        let canopy = land_woods(q, level);
        let trees = canopy.high * 0.85 * smoothstep(0.25, 0.65, canopy.cover) * smoothstep(0.65 * woods, woods, t);
        // Close by single points do, and far away one of them would be a needle as wide as a mountain.
        var land = 0.0;
        if level < 4.0 { land = land_near(q, level); } else { land = land_smooth(q, level); }
        let height = land + trees - rise * t;
        if height > highest {
            highest = height;
            // The sun is half a degree wide.
            soft = 0.6 + t * 0.011;
        }
        t *= 1.085;
        t += 1.0;
    }
    textureStore(to, at, rows.map, vec4f(highest, soft, 0.0, 0.0));
}
