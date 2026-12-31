//use plants
//use burnt
// Strews small plants around the camera. The same place always gets the same plant.

@group(1) @binding(0) var<uniform> views: array<View, 5>;
@group(1) @binding(1) var<storage, read_write> objects: array<Object>;
@group(1) @binding(2) var<storage, read_write> count: Count;
@group(1) @binding(3) var<storage, read> plants: array<Plant>;

struct Count {
    // Arguments for a dispatch, and then the number of plants.
    groups: u32,
    one: u32,
    another: u32,
    plants: atomic<u32>,
}

struct Plant {
    // How well it grows on each material.
    first: vec4f,
    second: vec4f,
    smallest: f32,
    largest: f32,
    // 1 if it is seen from farther away.
    tall: f32,
    kind: u32,
}

// Where the trees and rocks end, room for plants, and squares in a row.
struct Range {
    start: u32,
    room: u32,
    side: u32,
    tall: u32,
    square: f32,
    reach: f32,
}
var<immediate> range: Range;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let half = i32(range.side / 2u);
    let cell = vec2i(floor((g.eye.xz + g.focus.xz) / range.square)) + vec2i(id.xy) - half;
    let luck = random3(vec3u(bitcast<vec2u>(cell), 11u + range.tall));
    let more = random3(vec3u(bitcast<vec2u>(cell), 23u + range.tall));
    let p = (vec2f(cell) + 0.5 + (luck.xy - 0.5) * 0.9) * range.square;
    let far = distance(p, g.eye.xz + g.focus.xz);
    if far > range.reach || any(abs(p) > vec2f(HALF_LAND - 2.0)) { return; }

    var y = land_at(p);
    let uv = (p + HALF_LAND) / (2.0 * HALF_LAND);
    var first = textureSampleLevel(land_ground, smooth_clamp, uv, 0, 0.0);
    var second = textureSampleLevel(land_ground, smooth_clamp, uv, 1, 0.0);
    let slope = textureSampleLevel(land_normal, smooth_clamp, uv, 0.0).xy;
    // Nothing grows on walls, or where the sea comes.
    if dot(slope, slope) > 0.42 || y < 1.1 + luck.z * 6.0 { return; }
    // The tops of the rock blocks are turf.
    let on = (p - g.patch_area.xy) / g.patch_area.z;
    if all(on > vec2f(0.0)) && all(on < vec2f(1.0)) {
        let top = textureSampleLevel(patch_height, sharp_clamp, on, 0.0).r;
        if top > y {
            y = top;
            first = vec4f(1.0, 0.0, 0.0, 0.0);
            second = vec4f(0.0);
        } else if top < -500.0 {
            // On the walls nothing grows.
            return;
        }
    }
    let at = vec3f(p.x, y, p.y);
    if !is_seen(views[0], from_eye(at), 2.0) { return; }

    // Likes add up to a chance, and the rest stays empty.
    var sum = 0.0;
    var chosen = 0xffffffffu;
    var patchy = 0.55 + 0.9 * value_noise(p / 7.0);
    for (var i = 0u; i < arrayLength(&plants); i++) {
        let plant = plants[i];
        if u32(plant.tall) != range.tall { continue; }
        // Each kind has its own places.
        let here = value_noise(p / 9.0 + f32(i) * 37.0);
        let likes = dot(plant.first, first) + dot(plant.second, second);
        sum += likes * select(patchy, here * here * 3.0, i > 0u);
        if luck.z < sum {
            chosen = i;
            break;
        }
    }
    if chosen == 0xffffffffu || more.x < lawn_at(p) { return; }
    let fire = fired_at(p);
    var burnt = 0.0;
    if fire.burned { burnt = select(smoothstep(0.3, 1.6, fire.age - luck.y), 1.0, fire.again) * step(luck.x, blackened(fire) * 1.2); }
    if burnt >= 1.0 { return; }
    let plant = plants[chosen];
    // They sink into the ground at the edge, instead of popping up.
    let fade = 1.0 - smoothstep(0.72, 1.0, far / range.reach);
    let slot = atomicAdd(&count.plants, 1u);
    if slot >= range.room { return; }
    var object: Object;
    object.position = at;
    object.yaw = more.x * 2.0 * PI;
    object.scale = mix(plant.smallest, plant.largest, more.y) * fade * (1.0 - burnt);
    object.lean_x = slope.x * 0.8;
    object.lean_z = slope.y * 0.8;
    object.what = plant.kind | (u32(more.z * 65535.0) << 16u);
    objects[range.start + slot] = object;
}

@compute @workgroup_size(1)
fn finish() {
    let n = min(atomicLoad(&count.plants), range.room);
    atomicStore(&count.plants, n);
    count.groups = (n + 63u) / 64u;
    count.one = 1u;
    count.another = 1u;
}
