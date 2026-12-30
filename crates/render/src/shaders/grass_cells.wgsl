//use plants
//use blades
// Finds squares of land with grass that the camera sees, and how many blades each needs.

@group(1) @binding(0) var<uniform> views: array<View, 5>;
@group(1) @binding(1) var<storage, read_write> cells: array<u32>;
@group(1) @binding(2) var<storage, read_write> count: Count;
@group(1) @binding(3) var pyramid: texture_2d<f32>;

struct Count {
    groups: atomic<u32>,
    one: u32,
    another: u32,
    unused: u32,
}

struct Range {
    side: u32,
    thick: f32,
}
var<immediate> range: Range;

fn is_hidden(p: vec3f, radius: f32) -> bool {
    let clip = g.steady * vec4f(p, 1.0);
    let far = clip.w;
    if far < radius + 4.0 { return false; }
    let middle = clip.xy / far * vec2f(0.5, -0.5) + 0.5;
    let reach = radius * g.focal / (far - radius) / g.size;
    let low = saturate(middle - reach);
    let high = saturate(middle + reach);
    let wide = (high - low) * vec2f(textureDimensions(pyramid));
    let level = ceil(log2(max(max(wide.x, wide.y), 1.0)));
    let a = textureSampleLevel(pyramid, sharp_clamp, low, level).r;
    let b = textureSampleLevel(pyramid, sharp_clamp, vec2f(high.x, low.y), level).r;
    let c = textureSampleLevel(pyramid, sharp_clamp, vec2f(low.x, high.y), level).r;
    let d = textureSampleLevel(pyramid, sharp_clamp, high, level).r;
    return g.near / (far - radius) < min(min(a, b), min(c, d));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let cell = vec2i(floor((g.eye.xz + g.focus.xz) / CELL)) + vec2i(id.xy) - i32(range.side / 2u);
    let p = (vec2f(cell) + 0.5) * CELL;
    if any(abs(p) > vec2f(HALF_LAND - 8.0)) { return; }
    var y = land_at(p);
    var grown = 0.0;
    for (var i = 0; i < 5; i++) {
        let o = select(vec2f(f32(i & 1), f32(i >> 1)) * 2.4 - 1.2, vec2f(0.0), i == 4);
        let here = textureSampleLevel(land_ground, smooth_clamp, land_part(p + o), 0, 0.0);
        grown = max(grown, here.x + here.y * 0.4);
    }
    // Rocks can end inside a square, so it reaches from the lowest ground in it to the highest.
    var low = y;
    for (var i = 0; i < 9; i++) {
        let o = vec2f(f32(i % 3), f32(i / 3)) * 1.95 - 1.95;
        let on = (p + o - g.patch_area.xy) / g.patch_area.z;
        if all(on > vec2f(0.0)) && all(on < vec2f(1.0)) {
            let top = textureSampleLevel(patch_height, sharp_clamp, on, 0.0).r;
            if top > y {
                y = top;
                grown = 1.0;
            }
        }
    }
    let tall = 0.5 * (y - low);
    y -= tall;
    if grown < 0.06 { return; }
    let slope = textureSampleLevel(land_normal, smooth_clamp, land_part(p), 0.0).xy;
    if dot(slope, slope) > 0.55 { return; }
    let radius = 3.2 + length(slope) * 4.0 + tall;
    let at = from_eye(vec3f(p.x, y + 0.3, p.y));
    let far = max(detail_far(at) - 2.9, 0.0);
    if far > g.grass_reach || !is_seen(views[0], at, radius) || is_hidden(at, radius) { return; }
    let groups = u32(ceil(CELL_BLADES * kept(far) * crowd(p) * range.thick / f32(GROUP)));
    let first = atomicAdd(&count.groups, groups);
    let place = vec2u(cell + 1024);
    for (var i = 0u; i < groups && first + i < MOST_GROUPS; i++) {
        cells[first + i] = place.x | (place.y << 11u) | (i << 22u);
    }
}

@compute @workgroup_size(1)
fn finish() {
    atomicStore(&count.groups, min(atomicLoad(&count.groups), MOST_GROUPS));
    count.one = 1u;
    count.another = 1u;
}
