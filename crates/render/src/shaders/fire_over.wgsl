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
    // Nine pixels around it, because each one saw other places in the fire.
    let sharp = select(2.0, 3.5, g.fire_step == 1u);
    let at = (vec2f(pixel) - vec2f(fire_pixel(vec2u(0u)))) / f32(g.fire_step);
    let middle = round(at);
    let own = far_at(pixel);
    var sum = vec4f(0.0);
    var weight = 1e-5;
    var mean = 0.0;
    var covers = 1e-5;
    for (var i = 0; i < 9; i++) {
        let to = middle + vec2f(f32(i % 3), f32(i / 3)) - 1.0;
        let q = vec2u(clamp(vec2i(to), vec2i(0), size - 1));
        let m = textureLoad(motion_map, q, 0);
        // Pixels that see something at another distance don't belong to this one, if that is where the fire is.
        let other = far_at(fire_pixel(q));
        let end = m.z / max(m.a, 0.01) * 1.5 + 4.0;
        let apart = abs(min(own, end) - min(other, end)) / (0.02 * min(own, end) + 0.25);
        let off = to - at;
        let w = exp(-sharp * dot(off, off) - min(apart, 30.0)) + 1e-5;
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
