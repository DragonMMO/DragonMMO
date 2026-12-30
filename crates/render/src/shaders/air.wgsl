//use shared
// Light of the sky on things, highlights, and haze. The file that uses this has `ambient` and `air`.

fn ambient_on(n: vec3f) -> vec3f {
    let sum = ambient[0].rgb * 0.282095
        + 0.488603 * (ambient[1].rgb * n.y + ambient[2].rgb * n.z + ambient[3].rgb * n.x)
        + 1.092548 * (ambient[4].rgb * n.x * n.y + ambient[5].rgb * n.y * n.z + ambient[7].rgb * n.x * n.z)
        + 0.315392 * ambient[6].rgb * (3.0 * n.z * n.z - 1.0)
        + 0.546274 * ambient[8].rgb * (n.x * n.x - n.y * n.y);
    return max(sum, vec3f(0.0));
}

fn shine(n: vec3f, v: vec3f, l: vec3f, rough: f32) -> f32 {
    let h = normalize(v + l);
    let a = max(rough * rough, 0.02);
    let nh = saturate(dot(n, h));
    let nl = saturate(dot(n, l));
    let nv = abs(dot(n, v)) + 1e-3;
    let d = a * a / (PI * square(nh * nh * (a * a - 1.0) + 1.0));
    let visible = 0.5 / mix(2.0 * nl * nv, nl + nv, a);
    let f = 0.04 + 0.96 * pow(1.0 - saturate(dot(v, h)), 5.0);
    return min(d * visible * f * nl, 40.0);
}

fn through_air(color: vec3f, uv: vec2f, far: f32) -> vec3f {
    let slices = 32.0;
    let z = sqrt(saturate(far / haze_reach(uv)));
    let first = 1.0 / slices;
    var haze = textureSampleLevel(air, smooth_clamp, vec3f(uv, max(z, first) - 0.5 / slices), 0.0);
    if z < first {
        // Inside the first slice it grows evenly from nothing.
        let t = square(z / first);
        haze = vec4f(haze.rgb * t, mix(1.0, haze.a, t));
    }
    return color * haze.a + haze.rgb;
}
