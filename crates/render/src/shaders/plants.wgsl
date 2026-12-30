//use shared
// Tables of everything that grows or lies around. The card chooses from them what to draw.

struct Object {
    position: vec3f,
    yaw: f32,
    scale: f32,
    // How far it leans east and south. Two numbers, because a pair would leave a gap.
    lean_x: f32,
    lean_z: f32,
    // Kind in the lower half, luck in the upper one.
    what: u32,
}

struct Kind {
    first: u32,
    variants: u32,
    // A ball around it: how high its middle is, and its radius.
    middle: f32,
    radius: f32,
    // 0 for what stands in the grass. That throws no shadow, so one under a flower would look like a hole.
    shadow: u32,
    // Three numbers, because a vector would leave a gap.
    unused: array<u32, 3>,
}

struct Variant {
    // Taken if the luck is below this.
    limit: u32,
    // Its levels of detail, finest first.
    first: u32,
    levels: u32,
    // The draw with pictures for far away, or NONE.
    far: u32,
}

// One level of one variant, which is one draw. For pictures of far trees, `indices` is their layer,
// and `uv_low.y` the radius.
struct Batch {
    low: vec3f,
    indices: u32,
    span: vec3f,
    first_index: u32,
    uv_low: vec2f,
    uv_span: vec2f,
    base_vertex: i32,
    triangles: f32,
    height: f32,
    // Metres that the tip moves in a wind of 10 m/s.
    sway: f32,
    // Metres across and along the picture of a leaf, or 0 if it isn't a tree.
    leaf: vec2f,
    // Where a leaf is widest: across from its middle, and along from the stalk.
    kite: vec2f,
}

struct View {
    // Metres inside each side, relative to the eye.
    sides: array<vec4f, 5>,
    // Pixels per metre, at 1 m for the camera. Triangles per pixel. Smallest size in pixels.
    pixels: f32,
    density: f32,
    smallest: f32,
    // Trees with fewer pixels are pictures for the camera. 0 for the sun.
    pictures: f32,
}

const VIEWS: u32 = 5u;
// Each view has a list of what it draws. One more is for what the camera sees changing its detail.
const LISTS: u32 = 6u;
const CHANGING: u32 = 5u;
const MOST_BATCHES: u32 = 2048u;
const BATCH_BITS: u32 = 11u;

/// An entry of the lists: the object, its batch, and which share of its pixels it shows. While detail
/// changes, two meshes share the pixels between them.
fn entry(index: u32, batch: u32, low: f32, high: f32) -> vec2u {
    return vec2u((index << BATCH_BITS) | batch, pack2x16unorm(vec2f(low, high)));
}

/// Whether a mesh has a pixel for itself.
fn has_pixel(pixel: vec2f, share: u32) -> bool {
    let part = unpack2x16unorm(share);
    let luck = grain(pixel.yx + 17.0);
    return luck >= part.x && luck < part.y;
}

fn is_seen(view: View, p: vec3f, radius: f32) -> bool {
    for (var i = 0; i < 5; i++) {
        if dot(view.sides[i].xyz, p) + view.sides[i].w < -radius { return false; }
    }
    return true;
}
