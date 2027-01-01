//use fullscreen
//use shared
//use air
//use under
//use heat
// Lays the fire over the picture.

@group(1) @binding(0) var flames: texture_2d<f32>;
@group(1) @binding(1) var motion_map: texture_2d<f32>;
@group(1) @binding(2) var depth_map: texture_depth_2d;
@group(1) @binding(3) var clouds: texture_2d<f32>;
@group(1) @binding(4) var cloud_far: texture_2d<f32>;
@group(1) @binding(5) var air: texture_3d<f32>;
@group(1) @binding(6) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(7) var<storage, read> exposure: vec4f;

fn far_at(pixel: vec2u) -> f32 { return g.near / max(textureLoad(depth_map, pixel, 0), 1e-7); }

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    let pixel = vec2u(corner.position.xy);
    let size = vec2i(ceil(g.size / f32(g.fire_step)));
    // Pixels around it, because each one saw other places in the fire. `grain` spreads those so that any three by three have
    // all of them. So if flames are drawn at half the size, all nine count the same, or the rest would show as dots.
    // Sixteen are in reach, and those at the edge only count as far as the square around this pixel covers them.
    let half = g.fire_step > 1u;
    let side = select(3, 4, half);
    let at = (vec2f(pixel) - vec2f(fire_pixel(vec2u(0u)))) / f32(g.fire_step);
    let first = select(round(at), floor(at), half) - 1.0;
    let own = far_at(pixel);
    var sum = vec4f(0.0);
    var weight = 1e-5;
    var mean = 0.0;
    var covers = 1e-5;
    for (var i = 0; i < side * side; i++) {
        let to = first + vec2f(f32(i % side), f32(i / side));
        let q = vec2u(clamp(vec2i(to), vec2i(0), size - 1));
        let m = textureLoad(motion_map, q, 0);
        // Pixels that see something at another distance don't belong to this one, if that is where the fire is.
        let other = far_at(fire_pixel(q));
        let end = m.z / max(m.a, 0.01) * 1.5 + 4.0;
        let apart = abs(min(own, end) - min(other, end)) / (0.02 * min(own, end) + 0.25);
        let off = to - at;
        let inside = saturate(2.0 - abs(off));
        let w = select(exp(-3.5 * dot(off, off)), inside.x * inside.y, half) * exp(-min(apart, 30.0)) + 1e-5;
        sum += textureLoad(flames, q, 0) * w;
        weight += w;
        mean += m.z * w;
        covers += m.a * w;
    }
    let c = sum / weight;
    if c.a < 0.001 { discard; }
    let far = mean / covers;
    var light = c.rgb;
    if g.under > 0.0 {
        light = through_water(light, normalize(away(corner.uv, 0.5)) * far, 0.5);
    } else {
        // Haze in front of it covers no more than the fire does.
        let clear = through_air(vec3f(0.0), corner.uv, far);
        light = through_air(light, corner.uv, far) - clear * (1.0 - c.a);
    }
    var left = 1.0 - c.a;
    if textureSampleLevel(cloud_far, sharp_clamp, corner.uv, 0.0).r < far {
        let through = textureSampleLevel(clouds, smooth_clamp, corner.uv, 0.0).a;
        light *= through;
        left = mix(1.0, left, through);
    }
    return vec4f(light * dazzled(exposure.x), left);
}
