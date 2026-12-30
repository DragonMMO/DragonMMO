//use plants
// Puts what was found into the parts of the list that belong to each draw.

@group(1) @binding(0) var<storage, read> found: array<vec2u>;
@group(1) @binding(1) var<storage, read> number: array<u32>;
@group(1) @binding(2) var<storage, read_write> counts: array<atomic<u32>>;
@group(1) @binding(3) var<storage, read_write> visible: array<vec2u>;

struct Range {
    view: u32,
    room: u32,
}
var<immediate> range: Range;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= min(number[range.view * 8u + 3u], range.room) { return; }
    let one = found[range.view * range.room + id.x];
    let batch = one.x & (MOST_BATCHES - 1u);
    let slot = atomicAdd(&counts[range.view * MOST_BATCHES + batch], 1u);
    visible[range.view * range.room + slot] = one;
}
