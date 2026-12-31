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
    if seen.kind == 5u {
        // Unfold the two 45-degree ends. Each row then has the same width.
        let half_h = seen.shape.y * 0.5;
        let width = seen.shape.x - half_h;
        let inset = half_h - abs(seen.local.y * seen.shape.y - half_h);
        let x = seen.local.x * seen.shape.x - inset;
        let edge = min(inset, min(x, width - x) * 0.7071);
        let rim = max(1.0, half_h * 0.12);
        // A vertical cut across a partial scale, tapering with the ends near empty and full.
        let cut = seen.at * width + (half_h * 0.5 - inset) * (1.0 - abs(2.0 * seen.at - 1.0));
        let fill = saturate(cut - x + 0.5);
        let light = 1.2 - seen.local.y;
        let shine = 0.42 * (1.0 - smoothstep(0.2, 0.46, seen.local.y));
        let tint = mix(vec3f(1.0, 0.462, 0.027), seen.color.rgb, fill.x);
        let face = mix(vec3f(0.025, 0.018, 0.018), tint * light + shine, fill.y);
        let gold = select(vec3f(0.46, 0.28, 0.12), vec3f(1.0, 0.67, 0.32), seen.at.y > 0.0);
        let border = mix(vec3f(0.006), gold, saturate(edge - rim + 0.5));
        let color = mix(border, face, saturate(edge - 2.0 * rim + 0.5));
        return vec4f(color, seen.color.a * saturate(edge + 0.5));
    }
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
            // A painting has up to four times as many texels as pixels here, so one sample would skip some of them.
            let grid = vec2f(textureDimensions(icons)) / 192.0;
            var paint = vec4f(0.0);
            for (var i = 0; i < 4; i++) {
                let part = (vec2f(f32(i & 1), f32(i >> 1)) - 0.5) * 0.5 / seen.shape.xy;
                // Stay inside one painting, even at the edge of a slot.
                let uv = (seen.at + mix(vec2f(0.01), vec2f(0.99), saturate(seen.local + part))) / grid;
                paint += 0.25 * textureSampleLevel(icons, smooth_clamp, uv, 0.0);
            }
            color *= paint;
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
