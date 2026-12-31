//use fire
// Sixteen lamps along the fire, which light everything around it. See `lamps.wgsl`.

@group(1) @binding(3) var coarse: texture_3d<f32>;
@group(1) @binding(4) var<storage, read_write> lamps: array<vec4f, 68>;

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(coarse);
    var light = vec3f(0.0);
    var at = vec3f(0.0);
    var weight = 1e-5;
    for (var x = id.x * size.x / 16u; x < (id.x + 1u) * size.x / 16u; x++) {
        for (var y = 0u; y < size.y; y++) {
            for (var z = 0u; z < size.z; z++) {
                let c = textureLoad(coarse, vec3u(x, y, z), 0).rgb;
                let w = c.r + c.g;
                light += c;
                weight += w;
                at += (vec3f(vec3u(x, y, z)) + 0.5) * 4.0 * fire.cell * w;
            }
        }
    }
    if id.x == 0u {
        // The jet right at the mouth lights the head.
        let c = hot(0.95) * smoothstep(0.0, 5.0, fire.stream.y - fire.stream.x) * smoothstep(3.0, 0.0, fire.stream.x)
            * 5.0 / square(4.0 * fire.cell);
        light += c;
        weight += c.r + c.g;
        at += (fire.mouth + fire.ahead * 1.6) * (c.r + c.g);
    }
    // The fire hides a good part of its own light.
    let area = square(4.0 * fire.cell * fire.scale) * 0.32;
    lamps[id.x * 2u + 2u] = vec4f(in_world(at / weight), 0.0);
    // What it lights should keep a little of its own colour.
    lamps[id.x * 2u + 3u] = vec4f(mix(light, vec3f(brightness(light)), 0.12) * area, 0.0);
}
