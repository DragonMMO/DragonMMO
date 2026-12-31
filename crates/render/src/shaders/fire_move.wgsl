//use fire
// Moves the gas along with itself, feeds it with drops, burns the fuel, and lets it rise and cool.

@group(1) @binding(3) var velocity: texture_3d<f32>;
// Heat, fuel, soot, and how fast it burns.
@group(1) @binding(4) var state: texture_3d<f32>;
@group(1) @binding(5) var whirls: texture_3d<f32>;
@group(1) @binding(6) var solid: texture_3d<f32>;
@group(1) @binding(7) var noise: texture_3d<f32>;
@group(1) @binding(8) var to_velocity: texture_storage_3d<rgba16float, write>;
@group(1) @binding(9) var to_state: texture_storage_3d<rgba16float, write>;

fn solid_at(id: vec3i, step: vec3i) -> f32 {
    return textureLoad(solid, clamp(id + step, vec3i(0), vec3i(fire.cells) - 1), 0).r;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let dt = fire.dt;
    let p = middle(id);
    let i = vec3i(id);
    let around = textureLoad(solid, i, 0).rg;
    if around.r < -fire.cell {
        textureStore(to_velocity, id, vec4f(0.0));
        textureStore(to_state, id, vec4f(0.0));
        return;
    }
    // Where the gas in this cell came from, in two half steps.
    let q = (fire.to_old * vec4f(p, 1.0)).xyz;
    let first = textureSampleLevel(velocity, smooth_clamp, part(q), 0.0).xyz;
    let second = textureSampleLevel(velocity, smooth_clamp, part(q - first * dt * 0.5), 0.0).xyz;
    let from_there = part(q - second * dt);
    var v = vec3f(0.0);
    var s = vec4f(0.0);
    var pressure = 0.0;
    if fire.fresh == 0.0 && all(from_there > vec3f(0.0)) && all(from_there < vec3f(1.0)) {
        let old = textureSampleLevel(velocity, smooth_clamp, from_there, 0.0);
        v = old.xyz;
        pressure = old.w;
        s = textureSampleLevel(state, smooth_clamp, from_there, 0.0);
        // Whirls that the cells swallow get some of their strength back.
        let u = part(q);
        let e = 1.0 / fire.cells;
        let whirl = textureSampleLevel(whirls, smooth_clamp, u, 0.0).xyz;
        let slope = vec3f(
            textureSampleLevel(whirls, smooth_clamp, u + vec3f(e.x, 0.0, 0.0), 0.0).w - textureSampleLevel(whirls, smooth_clamp, u - vec3f(e.x, 0.0, 0.0), 0.0).w,
            textureSampleLevel(whirls, smooth_clamp, u + vec3f(0.0, e.y, 0.0), 0.0).w - textureSampleLevel(whirls, smooth_clamp, u - vec3f(0.0, e.y, 0.0), 0.0).w,
            textureSampleLevel(whirls, smooth_clamp, u + vec3f(0.0, 0.0, e.z), 0.0).w - textureSampleLevel(whirls, smooth_clamp, u - vec3f(0.0, 0.0, e.z), 0.0).w);
        v += cross(slope / (length(slope) + 0.01), whirl) * fire.cell * 5.5 * dt;
        v = (fire.turn_old * vec4f(v, 0.0)).xyz;
    }
    var heat = s.x;
    var fuel = s.y;
    var soot = s.z;

    // Drops drag the air along and feed the fire on the way that they came in this step.
    let range = slices[id.x];
    for (var k = range.x; k < range.y; k++) {
        let drop = drops[k];
        let way = drop.velocity * dt;
        let t = saturate(dot(p - drop.at + way, way) / max(dot(way, way), 1e-4));
        let far = length(p - drop.at + way * (1.0 - t));
        let w = smoothstep(drop.radius, drop.radius * 0.25, far);
        if w > 0.0 {
            v = mix(v, drop.velocity, w * saturate(14.0 * dt * drop.fuel));
            fuel = max(fuel, w * drop.fuel);
            heat = max(heat, w * drop.heat);
            // Around the hot part there is no cold smoke yet.
            soot = max(soot, w * w * drop.soot);
        }
    }

    let burnt = min(fuel, fuel * 3.4 * smoothstep(0.10, 0.45, heat) * dt);
    fuel -= burnt;
    heat += burnt * 1.75;
    soot += burnt * 0.9;
    // Hot soot loses its heat as light, with the fourth power of how hot it is.
    heat = heat / pow(1.0 + 3.0 * 2.1 * heat * heat * heat * dt, 0.3333);
    heat = max(heat * exp(-0.75 * dt) - 0.03 * dt, 0.0);
    // Clean fire: once it is cold, its smoke thins out soon.
    soot *= exp(-(0.7 + 2.8 * (1.0 - smoothstep(0.08, 0.35, heat))) * dt);
    fuel *= exp(-0.3 * dt);
    if soot < 0.002 { soot = 0.0; }

    // Hot gas rises, and tumbles in whirls that are smaller than a cell.
    let world = in_world(p) / fire.scale;
    let up = vec3f(fire.turn[0].y, fire.turn[1].y, fire.turn[2].y);
    v += up * heat * 17.0 * dt;
    let n = textureSampleLevel(noise, smooth_repeat, world / 13.0 + vec3f(0.0, -fire.time * 0.35, fire.time * 0.21), 0.0).xyz - 0.5;
    v += n * 90.0 * smoothstep(0.05, 0.5, heat) * dt;
    v *= exp(-(0.25 + 4.0 * around.g) * dt);

    // Nothing flows into solid things.
    if around.r < fire.cell * 1.2 {
        let slope = vec3f(
            solid_at(i, vec3i(1, 0, 0)) - solid_at(i, vec3i(-1, 0, 0)),
            solid_at(i, vec3i(0, 1, 0)) - solid_at(i, vec3i(0, -1, 0)),
            solid_at(i, vec3i(0, 0, 1)) - solid_at(i, vec3i(0, 0, -1)));
        let out = slope / max(length(slope), 1e-4);
        v -= out * min(dot(v, out), 0.0);
        if around.r < 0.0 {
            v = vec3f(0.0);
            heat *= 0.5;
            soot *= 0.5;
            fuel *= 0.9;
        }
    }

    // Nothing piles up at the sides of the block. `fire_march.wgsl` hides them.
    let room = min(p, fire.cells * fire.cell - p);
    let keep = smoothstep(0.0, 2.0 * fire.cell, min(room.x, min(room.y, room.z)));
    textureStore(to_velocity, id, vec4f(v, pressure));
    textureStore(to_state, id, vec4f(heat, fuel, soot, burnt / dt) * keep);
}
