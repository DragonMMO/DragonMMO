//use lamps
// Measures how bright the picture is, and lets the eye get used to it.

@group(1) @binding(0) var given: texture_2d<f32>;
@group(1) @binding(1) var<storage, read_write> bins: array<atomic<u32>, 64>;
@group(1) @binding(2) var<storage, read_write> eye: Eye;
@group(1) @binding(3) var<storage, read> lamps: array<vec4f, 68>;

struct Eye {
    exposure: f32,
    unused: vec3f,
}

var<immediate> fresh: u32;

const LOW: f32 = -13.0;
const HIGH: f32 = 7.0;
// What the brightest tenth may have after exposure before all gets darker.
const GLARE: f32 = 1.3;
const DAZZLE: f32 = 1.1;

@compute @workgroup_size(8, 8)
fn count(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(given);
    if any(id.xy >= size) { return; }
    let light = log2(max(brightness(textureLoad(given, id.xy, 0).rgb), 1e-6));
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size) - 0.5;
    // What is in the middle and on the ground counts more.
    let weight = u32(16.0 * exp(-dot(uv, uv) * 2.0) * mix(0.55, 1.0, smoothstep(-0.3, 0.1, uv.y)));
    atomicAdd(&bins[u32(saturate((light - LOW) / (HIGH - LOW)) * 63.0)], weight);
}

@compute @workgroup_size(1)
fn settle() {
    var all = 0.0;
    for (var i = 0u; i < 64u; i++) { all += f32(atomicLoad(&bins[i])); }
    // Without the darkest and the brightest parts.
    var seen = 0.0;
    var sum = 0.0;
    var weight = 0.0;
    // The brightest tenth, without the sun itself.
    var bright = 0.0;
    var bright_weight = 0.0;
    for (var i = 0u; i < 64u; i++) {
        let n = f32(atomicExchange(&bins[i], 0u));
        let start = max(seen, all * 0.10);
        let end = min(seen + n, all * 0.92);
        let used = max(end - start, 0.0);
        sum += used * (LOW + (f32(i) + 0.5) / 63.0 * (HIGH - LOW));
        weight += used;
        let high = max(min(seen + n, all * 0.985) - max(seen, all * 0.89), 0.0);
        bright += high * (LOW + (f32(i) + 0.5) / 63.0 * (HIGH - LOW));
        bright_weight += high;
        seen += n;
    }
    let mean = sum / max(weight, 1.0);
    // Dark places stay darker than bright ones: the eye doesn't get used to all of it.
    var wanted = exp2(-mean * 0.80 - 2.35);
    // From inside a cave one still wants to see the sky.
    let glare = wanted * exp2(bright / max(bright_weight, 1.0));
    wanted *= pow(min(GLARE / glare, 1.0), 0.8);
    // A fire next to the eye dazzles it, however dark the rest is.
    var dazzles = 0.0;
    if lamps[0].w > 0.0 {
        var fire = 0.0;
        for (var i = 1; i <= 16; i++) { fire += brightness(lamps[i * 2 + 1].rgb); }
        let away = lamps[0].xyz - g.eye;
        dazzles = fire / (dot(away, away) + square(lamps[0].w * 0.06));
    }
    for (var i = 1; i <= i32(lamps[35].x); i++) {
        let away = lamps[34 + i * 2].xyz - g.eye;
        dazzles += brightness(lamps[35 + i * 2].rgb) / (dot(away, away) + 150.0);
    }
    wanted = min(wanted, DAZZLE / max(dazzles, 1e-5));
    let aim = clamp(wanted, 0.02, 30.0);
    // Eyes get used to light faster than to the dark.
    let t = 1.0 - exp(-max(g.time - g.last_time, 0.0) * select(1.6, 3.5, aim < eye.exposure));
    eye.exposure = select(exp2(mix(log2(max(eye.exposure, 1e-4)), log2(aim), t)), aim, fresh == 1u || eye.exposure <= 0.0);
}
