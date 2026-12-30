//use sky
// Light of the whole sky and the ground, as a few numbers that give it for any normal.

@group(1) @binding(0) var sky: texture_2d<f32>;
@group(1) @binding(1) var<storage, read_write> ambient: array<vec4f, 9>;

fn basis(n: vec3f) -> array<f32, 9> {
    return array<f32, 9>(
        0.282095,
        0.488603 * n.y, 0.488603 * n.z, 0.488603 * n.x,
        1.092548 * n.x * n.y, 1.092548 * n.y * n.z, 0.315392 * (3.0 * n.z * n.z - 1.0),
        1.092548 * n.x * n.z, 0.546274 * (n.x * n.x - n.y * n.y),
    );
}

// 64 threads look at 8 directions each, and the first one adds everything up.
const THREADS: u32 = 64u;
const COUNT: u32 = 512u;
var<workgroup> parts: array<array<vec3f, 9>, 64>;
var<workgroup> parts_down: array<vec3f, 64>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) thread: u32) {
    var sum = array<vec3f, 9>();
    var down = vec3f(0.0);
    for (var i = thread; i < COUNT; i += THREADS) {
        let y = (f32(i) + 0.5) / f32(COUNT);
        let turn = f32(i) * 2.399963;
        let flat = sqrt(1.0 - y * y);
        let way = vec3f(cos(turn) * flat, y, sin(turn) * flat);
        let light = min(textureSampleLevel(sky, smooth_repeat, sky_uv(way, eye_height()), 0.0).rgb, vec3f(30.0));
        // Clouds hide blue sky and are white themselves.
        let white = brightness(light) * vec3f(1.12, 1.08, 1.0);
        let seen = mix(light, white * 1.15, g.cloud_cover * 0.5) * 2.0 * PI / f32(COUNT);
        down += seen * y;
        let b = basis(way);
        for (var j = 0; j < 9; j++) { sum[j] += seen * b[j]; }
    }
    parts[thread] = sum;
    parts_down[thread] = down;
    workgroupBarrier();
    if thread != 0u { return; }
    for (var i = 1u; i < THREADS; i++) {
        down += parts_down[i];
        for (var j = 0; j < 9; j++) { sum[j] += parts[i][j]; }
    }
    // Sunlit land sends light up. It is mostly green. Only two of the numbers know the lower half.
    let bounce = (down + g.light * max(g.to_light.y, 0.0)) * vec3f(0.085, 0.100, 0.045) / PI;
    sum[0] += bounce * 0.282095 * 2.0 * PI;
    sum[1] -= bounce * 0.488603 * PI;
    // The falloff of each band turns it into light on a surface.
    for (var j = 0; j < 9; j++) {
        let band = select(select(0.785398, 2.094395, j < 4), PI, j == 0);
        // Light that bounces more than once makes shade a little brighter still.
        ambient[j] = vec4f(sum[j] * band * 1.3, 0.0);
    }
}
