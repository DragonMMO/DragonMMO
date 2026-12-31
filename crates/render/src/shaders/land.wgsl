//use ground
// The land: square patches of a fixed grid, larger and coarser with distance.

struct Patch {
    @location(0) corner: vec2f,
    // Metres between points, and the distances where it starts and ends to become coarser.
    @location(1) step: f32,
    @location(2) fade: vec2f,
}

// Where the land is cut open for the cave: less than 0 in the hole. The corner of the map as x and z,
// and its metres.
@group(1) @binding(0) var hole_map: texture_2d<f32>;
@group(1) @binding(1) var<uniform> hole_area: vec4f;

var<immediate> view: u32;

struct Seen {
    @builtin(position) @invariant clip: vec4f,
    @location(0) away: vec3f,
}

fn place(i: u32, square: Patch) -> vec3f {
    let grid = vec2f(f32(i % 65u), f32(i / 65u));
    var p = square.corner + grid * square.step;
    let flat = p - g.eye_cell.xz - g.eye_rest.xz - g.focus.xz;
    // Distance without the exact height, so that all views agree.
    let far = length(vec3f(flat.x, land_at(p) - g.eye.y - g.focus.y, flat.y));
    let t = saturate((far - square.fade.x) / (square.fade.y - square.fade.x));
    // Odd points slide onto their even neighbours.
    p -= fract(grid * 0.5) * 2.0 * square.step * t;
    // Coarse triangles would bulge out of steep walls and hide the cliffs that stand there. So walls
    // move back into the slope a little. Sinking them instead would leave single points at the edge
    // standing like teeth.
    let wide = square.step * (1.0 + t);
    let slope = textureSampleLevel(land_normal, smooth_clamp, land_part(p), log2(wide) + 1.0).xy;
    let steep = length(slope) / sqrt(max(1.0 - dot(slope, slope), 0.02));
    // Not around the cave, whose walls have to meet the land.
    let den = smoothstep(16.0, 30.0, distance(p, hole_area.xy + hole_area.z * 0.5));
    let wall = den * smoothstep(0.8, 1.8, steep);
    let down = slope / max(length(slope), 0.001);
    let back = land_at(p + down * wall * (0.35 * wide + 1.4));
    return vec3f(p.x, min(back, land_at(p)), p.y);
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, square: Patch) -> Seen {
    let away = from_eye(place(i, square));
    return Seen(g.clip * vec4f(away, 1.0), away);
}

@vertex
fn shadow(@builtin(vertex_index) i: u32, square: Patch) -> Seen {
    let away = from_eye(place(i, square));
    return Seen(g.shadow_clip[view] * vec4f(away, 1.0), away);
}

fn is_hole(p: vec3f) -> bool {
    let uv = (p.xz - hole_area.xy) / hole_area.z;
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { return false; }
    return textureSampleLevel(hole_map, smooth_clamp, uv, 0.0).r < 0.0;
}

@fragment
fn hole(seen: Seen) {
    if is_hole(seen.away + g.eye) { discard; }
}

@fragment
fn fragment(seen: Seen) -> Written {
    let p = seen.away + g.eye;
    let dx = dpdx(seen.away);
    let dy = dpdy(seen.away);
    let uv = land_uv(p.xz);
    let slope = textureSample(land_normal, smooth_clamp, (p.xz + HALF_LAND) / (2.0 * HALF_LAND)).xy;
    var n = normalize(vec3f(slope.x, sqrt(max(1.0 - dot(slope, slope), 0.01)), slope.y));
    // Coarse or moved triangles can be steeper than the map says. Rock seen from above would run down
    // them in streaks.
    var flat = normalize(cross(dy, dx));
    if flat.y < 0.0 { flat = -flat; }
    n = normalize(mix(n, flat, smoothstep(0.08, 0.30, n.y - flat.y)));
    let at = (p.xz + HALF_LAND) / (2.0 * HALF_LAND);
    // A little noise hides the squares of the material map.
    let wobble = (vec2f(value_noise(p.xz * 0.9), value_noise(p.zx * 0.9 + 9.0)) - 0.5) * (1.1 / HALF_LAND);
    let first = textureSample(land_ground, smooth_clamp, at + wobble, 0);
    let second = textureSample(land_ground, smooth_clamp, at + wobble, 1);
    var s = ground(p, n, dx * finer(), dy * finer(), first, second);
    // Grass, moss and what lies in woods burn. Bare earth, sand and stones only get black.
    let soft = saturate(first.x + first.y + first.z + second.w * 0.6) * smoothstep(0.62, 0.78, n.y);
    s = charred(s, p, max(length(dx), length(dy)), soft);
    return write(s, moved(g.steady * vec4f(seen.away, 1.0), g.before * vec4f(seen.away, 1.0)));
}
