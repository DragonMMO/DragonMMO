//use burnt
//use boxes
// How high flames stand on each square of the pages that burn now, and how high the ground is there.

// The first square of a page as x and z, its place in `burn_marks`, and the height that others count from.
@group(1) @binding(0) var<storage, read> pages: array<vec4f>;
@group(1) @binding(1) var to: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u, @builtin(workgroup_id) group: vec3u) {
    if any(id.xy >= vec2u(66u)) { return; }
    let page = pages[group.z];
    let slot = u32(page.z);
    let one = fired(textureLoad(burn_marks, vec2u(slot % 32u, slot / 32u) * 66u + id.xy, 0).r);
    let p = (page.xy + vec2f(id.xy) - 0.5) * 0.5 - HALF_LAND;
    var ground = land_at(p);
    let on = (p - g.patch_area.xy) / g.patch_area.z;
    if all(on > vec2f(0.0)) && all(on < vec2f(1.0)) { ground = max(ground, textureSampleLevel(patch_height, sharp_clamp, on, 0.0).r); }
    var tall = 0.0;
    if one.burned {
        let lasts = flame_seconds(one.heat);
        let tufts = noises(p, 5.3, 0.3);
        tall = (0.5 + 2.1 * one.heat) * (0.55 + 0.9 * tufts.r)
            * smoothstep(0.0, 0.7, one.age) * (1.0 - smoothstep(0.35 * lasts, lasts, one.age));
    }
    let at = vec2u(group.z % MAP_ROW, group.z / MAP_ROW) * 66u + id.xy;
    textureStore(to, at, vec4f(ground - page.w, tall, one.heat, 0.0));
}
