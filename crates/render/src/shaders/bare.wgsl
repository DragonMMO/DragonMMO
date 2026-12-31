//use nature
//use faces
// Takes pictures of trees without their leaves. See `bare.rs`.

// The mesh, the box of the pictures, and which picture as x and y.
var<immediate> job: vec4u;

struct Wood {
    @builtin(position) clip: vec4f,
    @location(0) near: f32,
}

@vertex
fn wood(point: Point) -> Wood {
    if materials[point.at.w].transmission > 0.0 { return Wood(vec4f(0.0), 0.0); }
    let batch = batches[job.x];
    let size = box_of(batches[job.y]);
    let axes = face_axes(vec2f(job.zw));
    let p = batch.low + vec3f(point.at.xyz) / 65535.0 * batch.span - vec3f(0.0, size.middle, 0.0);
    return Wood(vec4f(dot(p, axes.right) / size.half.x, dot(p, axes.up) / size.half.y, 0.5, 1.0), dot(p, axes.out) / size.ball * 0.5 + 0.5);
}

@fragment
fn cover(wood: Wood) -> @location(0) vec2f {
    return vec2f(1.0, wood.near);
}
