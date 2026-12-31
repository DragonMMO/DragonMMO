//use fire
// Metres from each cell to the nearest solid thing, less than 0 inside, and how much leaves hold air back.

@group(1) @binding(3) var relief: texture_2d<f32>;
@group(1) @binding(4) var to: texture_storage_3d<rg16float, write>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let p = in_world(middle(id));
    var ground = textureSampleLevel(relief, smooth_clamp, (p.xz - fire.relief.xy + 0.5) / fire.relief.z, 0.0).r;
    var leaves = 0.0;
    if fire.relief.w == 0.0 {
        let on = (p.xz - g.patch_area.xy) / g.patch_area.z;
        if all(on > vec2f(0.0)) && all(on < vec2f(1.0)) { ground = max(ground, textureSampleLevel(patch_height, sharp_clamp, on, 0.0).r); }
        let canopy = textureSampleLevel(land_canopy, smooth_clamp, land_part(p.xz), 0.0).rg;
        let high = (p.y - land_at(p.xz)) / max(canopy.g * 64.0, 1.0);
        leaves = canopy.r * smoothstep(0.15, 0.4, high) * smoothstep(1.05, 0.9, high);
    }
    // Slopes are nearer than what is straight below.
    var far = (p.y - ground) * 0.85;
    for (var i = 0u; i < fire.solid_count; i++) {
        let a = fire.solids[i][0];
        let b = fire.solids[i][1];
        let along = b.xyz - a.xyz;
        let t = saturate(dot(p - a.xyz, along) / max(dot(along, along), 1e-4));
        far = min(far, distance(p, a.xyz + along * t) - mix(a.w, b.w, t));
    }
    textureStore(to, id, vec4f(clamp(far / fire.scale, -50.0, 50.0), leaves, 0.0, 0.0));
}
