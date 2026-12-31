//use shared
// Letters and signs from the sheet, pixel for pixel.

@group(1) @binding(0) var letters: texture_2d<f32>;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
    @location(1) color: vec4f,
    @location(2) @interpolate(flat) shadow: u32,
}

@vertex
fn vertex(
    @builtin(vertex_index) i: u32,
    // Left, top, width and height in pixels.
    @location(0) place: vec4f,
    @location(1) color: vec4f,
    // Left and top on the sheet.
    @location(2) start: vec2f,
    // 1 for the shadow of the letter.
    @location(3) shadow: u32,
) -> Seen {
    let corner = array<vec2f, 6>(vec2f(0.0, 0.0), vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0), vec2f(1.0, 1.0))[i];
    let p = (place.xy + corner * place.zw) / g.output;
    return Seen(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), start + corner * place.zw, color, shadow);
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4f {
    // What moves with the world lies between the pixels of the sheet. All else lies on them, and stays as it is.
    let low = floor(seen.at - 0.5);
    let part = seen.at - 0.5 - low;
    let at = vec2i(low);
    let upper = mix(textureLoad(letters, at, 0), textureLoad(letters, at + vec2i(1, 0), 0), part.x);
    let lower = mix(textureLoad(letters, at + vec2i(0, 1), 0), textureLoad(letters, at + vec2i(1, 1), 0), part.x);
    let cover = mix(upper, lower, part.y);
    return vec4f(seen.color.rgb, seen.color.a * select(cover.r, cover.g, seen.shadow == 1u));
}
