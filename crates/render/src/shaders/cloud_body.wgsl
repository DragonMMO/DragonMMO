//use shared
// How dense a cloud is at a point. The file that uses this has `cloud_map` and `lumps`.

const THICK: f32 = 1250.0;
// The undersides of clouds are not all at one height.
const UNEVEN: f32 = 150.0;

/// `p` is in the world. `detail` is 0 for the rough shape alone, 1 with curls, 2 with small ones, and 3
/// for an eye right next to it.
/// Less than 0 is clear air, and tells how clear: 1 is some 400 metres to the next cloud.
fn cloud_at(p: vec3f, detail: i32) -> f32 {
    let map = textureSampleLevel(cloud_map, smooth_repeat, p.xz / 16000.0 + 0.5, 0.0).rgb;
    if map.r < 0.02 { return -1.0; }
    let h = (p.y - g.cloud_base - map.b * UNEVEN) / (THICK - UNEVEN);
    // From the underside to the top of this cloud.
    let t = h / (0.12 + 0.88 * map.g);
    if t <= 0.0 || t >= 1.15 { return -0.25; }
    // Wide below, and towers above.
    let room = map.r * (1.0 - t * t * saturate(t)) * mix(1.0, 0.75, saturate(t));
    let q = p - vec3f(g.drift.x, g.time * -1.2, g.drift.y);
    let large = textureSampleLevel(lumps, smooth_repeat, q.zyx / 4300.0 + 0.3, 0.0).r;
    let base = textureSampleLevel(lumps, smooth_repeat, q / 1700.0, 0.0).r;
    let s = min(room * 1.30 - 0.66, 0.40) + min(room * 2.0 - 0.5, 0.0) + (large - 0.60) * 1.3 + (base - 0.60) * 2.1 - 0.35 * smoothstep(0.14, 0.0, t);
    if s <= 0.0 { return min(s, -0.01); }
    var d = saturate(s * 2.6);
    if detail > 0 {
        // Air that swirls pulls the curls apart, so they have no even size.
        let drawn = q + (vec3f(base, large, 1.2 - base) - 0.6) * vec3f(520.0, 300.0, 520.0);
        // Round heads on top, and wisps below. They eat into the edge alone.
        let up = smoothstep(0.03, 0.25, t);
        let fine = saturate((textureSampleLevel(lumps, smooth_repeat, drawn.zxy / 830.0, 0.0).g - 0.5) * 2.2 + 0.5);
        d = eaten(d, mix(fine, 1.0 - fine, up) * 0.62);
        if detail > 1 && d > 0.0 {
            let small = saturate((textureSampleLevel(lumps, smooth_repeat, drawn.yzx / 233.0, 0.0).g - 0.5) * 2.6 + 0.5);
            d = eaten(d, mix(small, 1.0 - small, up) * 0.42);
            if detail > 2 && d > 0.0 {
                let tiny = saturate((textureSampleLevel(lumps, smooth_repeat, q.xzy / 71.0, 0.0).g - 0.5) * 2.6 + 0.5);
                d = eaten(d, mix(tiny, 1.0 - tiny, up) * 0.38);
            }
        }
    }
    // Shreds hang from the underside.
    var shreds = (1.0 - textureSampleLevel(lumps, smooth_repeat, q.zxy / 830.0, 0.0).g) * 0.07;
    if detail > 1 { shreds += (textureSampleLevel(lumps, smooth_repeat, q.yxz / 310.0, 0.0).g - 0.45) * 0.10; }
    let under = t - shreds * smoothstep(0.25, 0.0, t);
    // Thin at the edge, where the cloud dries up.
    d *= mix(smoothstep(0.0, 0.55, d), 1.0, 0.12);
    return d * smoothstep(0.0, 0.06, under) * (0.45 + 0.55 * smoothstep(0.0, 0.4, t));
}

fn eaten(d: f32, much: f32) -> f32 { return saturate((d - much) / (1.0 - much)); }
