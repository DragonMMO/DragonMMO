//use fullscreen
//use fire
//use air
// Lays the fire over the picture.

@group(1) @binding(3) var flames: texture_2d<f32>;
@group(1) @binding(4) var motion_map: texture_2d<f32>;
@group(1) @binding(5) var depth_map: texture_depth_2d;
@group(1) @binding(6) var clouds: texture_2d<f32>;
@group(1) @binding(7) var cloud_far: texture_2d<f32>;
@group(1) @binding(8) var air: texture_3d<f32>;
@group(1) @binding(9) var<storage, read> ambient: array<vec4f, 9>;
@group(1) @binding(10) var<storage, read> exposure: vec4f;

// How bright flames may get for eyes that are used to the dark. More would be a spot without a shape.
const DAZZLE: f32 = 0.25;

fn far_at(pixel: vec2u) -> f32 { return g.near / max(textureLoad(depth_map, pixel, 0), 1e-7); }

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    let pixel = vec2u(corner.position.xy);
    let size = vec2i(textureDimensions(flames));
    // Nine pixels around it, because each one saw other places in the fire.
    let at = (vec2f(pixel) - vec2f(fire.corner)) * 0.5;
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
        let other = far_at(min(q * 2u + fire.corner, vec2u(g.size) - 1u));
        let end = m.z * 1.5 + 4.0;
        let apart = abs(min(own, end) - min(other, end)) / (0.02 * min(own, end) + 0.25);
        let off = to - at;
        let w = exp(-1.4 * dot(off, off) - min(apart, 30.0)) + 1e-5;
        sum += textureLoad(flames, q, 0) * w;
        weight += w;
        mean += m.z * m.a * w;
        covers += m.a * w;
    }
    let c = sum / weight;
    if c.a > 0.999 { discard; }
    let far = mean / covers;
    var light = c.rgb;
    if g.under > 0.0 {
        light = through_water(light, far);
    } else {
        // Haze in front of it covers no more than the fire does.
        let clear = through_air(vec3f(0.0), corner.uv, far);
        light = through_air(light, corner.uv, far) - clear * c.a;
    }
    var left = c.a;
    if textureSampleLevel(cloud_far, sharp_clamp, corner.uv, 0.0).r < far {
        let through = textureSampleLevel(clouds, smooth_clamp, corner.uv, 0.0).a;
        light *= through;
        left = mix(1.0, left, through);
    }
    return vec4f(light * min(DAZZLE / max(exposure.x, 1e-4), 1.0), left);
}
