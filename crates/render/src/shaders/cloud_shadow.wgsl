//use shared
// The shadow of clouds. The file that uses this has their map.

fn cloud_shadow(p: vec3f) -> f32 {
    // Along the light to the height of the sea, where the map is.
    let q = p.xz - g.to_light.xz / max(g.to_light.y, 0.08) * p.y;
    let uv = q / 16000.0 + 0.5;
    let edge = smoothstep(0.5, 0.42, max(abs(uv.x - 0.5), abs(uv.y - 0.5)));
    return mix(1.0, textureSampleLevel(cloud_shade, smooth_clamp, uv, 0.0).r, edge);
}
