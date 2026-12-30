//use sky
// How much light is left after its way through the air to any height, for any angle.

@group(1) @binding(0) var to: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let uv = vec2f(id.xy) / (vec2f(textureDimensions(to)) - 1.0);
    let whole = sqrt(AIR_TOP * AIR_TOP - PLANET * PLANET);
    let rho = whole * uv.y;
    let r = sqrt(rho * rho + PLANET * PLANET);
    let least = AIR_TOP - r;
    let d = least + uv.x * (rho + whole - least);
    let up = select(clamp((whole * whole - rho * rho - d * d) / (2.0 * r * d), -1.0, 1.0), 1.0, d == 0.0);
    var lost = vec3f(0.0);
    let steps = 40.0;
    for (var i = 0.0; i < steps; i += 1.0) {
        let t = (i + 0.5) / steps * d;
        let height = sqrt(r * r + t * t + 2.0 * r * up * t) - PLANET;
        let air = air_at(height, 0.0);
        lost += air.lost * d / steps;
    }
    textureStore(to, id.xy, vec4f(exp(-lost), 1.0));
}
