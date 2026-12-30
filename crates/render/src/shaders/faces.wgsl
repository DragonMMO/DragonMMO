//use plants
// Far trees are pictures, taken from 8 × 8 directions over the half of all directions that looks
// down. `portrait.wgsl` takes them, and `far_trees.wgsl` shows them.

const FACES: f32 = 8.0;
const FACE_SIDE: f32 = 192.0;

struct Box {
    // Half the size of a picture in metres, the radius of a ball around the tree, and its middle.
    half: vec2f,
    ball: f32,
    middle: f32,
}

fn box_of(batch: Batch) -> Box {
    let wide = batch.span.x * 0.5;
    let ball = length(vec2f(wide, batch.span.y * 0.5));
    return Box(vec2f(wide, ball), ball, batch.low.y + batch.span.y * 0.5);
}

struct Axes {
    right: vec3f,
    up: vec3f,
    out: vec3f,
}

fn axes_for(out: vec3f) -> Axes {
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), out));
    return Axes(right, cross(out, right), out);
}

/// The way from the tree to the camera of a picture.
fn face_axes(face: vec2f) -> Axes {
    let e = face / (FACES - 1.0) * 2.0 - 1.0;
    let p = vec2f(e.x + e.y, e.x - e.y) * 0.5;
    return axes_for(normalize(vec3f(p.x, max(1.0 - abs(p.x) - abs(p.y), 0.0), p.y)));
}

/// The place among the pictures for a way to the camera.
fn face_at(out: vec3f) -> vec2f {
    let d = vec3f(out.x, max(out.y, 0.0), out.z);
    let p = d.xz / (abs(d.x) + d.y + abs(d.z));
    return (vec2f(p.x + p.y, p.x - p.y) * 0.5 + 0.5) * (FACES - 1.0);
}
