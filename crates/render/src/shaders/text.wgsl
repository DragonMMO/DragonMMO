//use shared
// Letters, signs and tiles over the finished picture.

@group(1) @binding(0) var letters: texture_2d<f32>;
@group(1) @binding(1) var icons: texture_2d<f32>;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
    @location(1) color: vec4f,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) local: vec2f,
    @location(4) @interpolate(flat) shape: vec3f,
}

@vertex
fn vertex(
    @builtin(vertex_index) i: u32,
    // Left, top, width and height in pixels.
    @location(0) place: vec4f,
    @location(1) color: vec4f,
    // Left and top on the sheet.
    @location(2) start: vec2f,
    @location(3) kind: u32,
    @location(4) radius: f32,
) -> Seen {
    let corner = array<vec2f, 6>(vec2f(0.0, 0.0), vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0), vec2f(1.0, 1.0))[i];
    let p = (place.xy + corner * place.zw) / g.output;
    let at = select(start + corner * place.zw, start, kind >= 2u);
    return Seen(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), at, color, kind, corner, vec3f(place.zw, radius));
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4f {
    if seen.kind == 4u {
        // The full ring and the part still filled use exactly the same pixels.
        let v = (seen.local - 0.5) * seen.shape.xy;
        let r = seen.shape.z;
        let d = length(v) - r;
        let turn = fract(atan2(v.x, -v.y) / 6.2831853 + 1.0);
        let alpha = clamp(min(-d, d + seen.at.x) + 0.5, 0.0, 1.0);
        return vec4f(seen.color.rgb, seen.color.a * select(0.0, alpha, turn < seen.at.y));
    }
    if seen.kind >= 2u {
        // Signed distance to a rectangle with rounded corners.
        let radius = min(seen.shape.z, 0.5 * min(seen.shape.x, seen.shape.y));
        let q = (abs(seen.local - 0.5) - 0.5) * seen.shape.xy + radius;
        let edge = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - radius;
        var color = seen.color;
        if seen.kind == 3u {
            // Stay inside one painting, even at the edge of a slot.
            let uv = (seen.at + mix(vec2f(0.01), vec2f(0.99), seen.local)) / vec2f(3.0, 1.0);
            color *= textureSampleLevel(icons, smooth_clamp, uv, 0.0);
        }
        return vec4f(color.rgb, color.a * clamp(0.5 - edge, 0.0, 1.0));
    }
    // What moves with the world lies between the pixels of the sheet. All else lies on them, and stays as it is.
    let low = floor(seen.at - 0.5);
    let part = seen.at - 0.5 - low;
    let at = vec2i(low);
    let upper = mix(textureLoad(letters, at, 0), textureLoad(letters, at + vec2i(1, 0), 0), part.x);
    let lower = mix(textureLoad(letters, at + vec2i(0, 1), 0), textureLoad(letters, at + vec2i(1, 1), 0), part.x);
    let cover = mix(upper, lower, part.y);
    return vec4f(seen.color.rgb, seen.color.a * select(cover.r, cover.g, seen.kind == 1u));
}
