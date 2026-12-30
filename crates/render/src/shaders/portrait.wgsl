//use nature
//use faces
// Takes the pictures of trees. Only `tools portraits` runs it.

// The mesh, the box of the pictures, and which picture as x and y.
var<immediate> job: vec4u;

struct Sitter {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) material: u32,
    @location(3) inside: f32,
    @location(4) near: f32,
}

@vertex
fn portrait(point: Point) -> Sitter {
    let batch = batches[job.x];
    let size = box_of(batches[job.y]);
    let axes = face_axes(vec2f(job.zw));
    let local = batch.low + vec3f(point.at.xyz) / 65535.0 * batch.span;
    let p = local - vec3f(0.0, size.middle, 0.0);
    let near = dot(p, axes.out) / size.ball;
    let crown = crown_at(local, unpack_direction(point.normal), batch, materials[point.at.w].transmission > 0.0);
    var sitter: Sitter;
    sitter.clip = vec4f(dot(p, axes.right) / size.half.x, dot(p, axes.up) / size.half.y, near * 0.49 + 0.5, 1.0);
    sitter.normal = crown.xyz;
    sitter.uv = batch.uv_low + point.uv * batch.uv_span;
    sitter.material = point.at.w;
    sitter.inside = crown.w;
    sitter.near = near;
    return sitter;
}

struct Taken {
    @location(0) color: vec4f,
    @location(1) shape: vec4f,
}

@fragment
fn develop(sitter: Sitter) -> Taken {
    let m = materials[sitter.material];
    var color = m.tint;
    let dx = dpdx(sitter.uv);
    let dy = dpdy(sitter.uv);
    if m.color != NONE { color *= textureSampleGrad(pictures[m.color], fine_repeat, picture_at(sitter.uv, m.foot), dx, dy).rgb; }
    // The upper half of the last number is for leaves.
    let leaf = m.transmission > 0.0;
    if leaf { color = leaf_color(color, m.transmission); }
    let open = sitter.inside * 0.5 + select(0.0, 0.5, leaf);
    let axes = face_axes(vec2f(job.zw));
    var n = normalize(sitter.normal);
    // What the camera sees faces it, so two numbers are enough.
    n = normalize(vec3f(dot(n, axes.right), dot(n, axes.up), max(dot(n, axes.out), 0.05)));
    return Taken(vec4f(color, 1.0), vec4f(n.xy, sitter.near, open));
}
