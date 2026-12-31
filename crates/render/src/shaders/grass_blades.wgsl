//use plants
//use blades
//use burnt
// Works out each blade once, and drops those that nobody sees.

@group(1) @binding(0) var<uniform> views: array<View, 5>;
@group(1) @binding(1) var<storage, read> cells: array<u32>;
@group(1) @binding(2) var<storage, read_write> blades: array<Blade>;
@group(1) @binding(3) var<storage, read_write> draws: array<Draw, 4>;

struct Draw {
    indices: atomic<u32>,
    instances: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

struct Range {
    side: u32,
    thick: f32,
}
var<immediate> range: Range;

@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) i: u32) {
    let packed = cells[group.x];
    let cell = vec2i(vec2u(packed & 2047u, (packed >> 11u) & 2047u)) - 1024;
    let n = (packed >> 22u) * GROUP + i;
    let luck = random3(vec3u(bitcast<vec2u>(cell), n * 2u + 91u));
    let more = random3(vec3u(bitcast<vec2u>(cell), n * 2u + 92u));
    let start = random3(vec3u(bitcast<vec2u>(cell), 5u)).xy;
    // Any number of the first points covers the square evenly.
    let even = start + f32(n) * vec2f(0.75487767, 0.56984029);
    // Rows show in short grass, so its blades stray farther.
    let stray = mix(0.035, 0.17, lawn_at((vec2f(cell) + 0.5) * CELL));
    let spot = fract(even) + (luck.xy - 0.5) * stray;
    let p = (vec2f(cell) + spot) * CELL;

    var y = land_at(p);
    let rough_far = detail_far(from_eye(vec3f(p.x, y, p.y)));
    let limit = kept(rough_far) * crowd(p) * range.thick;
    let rank = (f32(n) + 0.5) / CELL_BLADES;
    if rank > limit { return; }

    let uv = land_part(p);
    let first = textureSampleLevel(land_ground, smooth_clamp, uv, 0, 0.0);
    var grown = first.x + first.y * 0.30;
    var slope = textureSampleLevel(land_normal, smooth_clamp, uv, 0.0).xy;
    let on = (p - g.patch_area.xy) / g.patch_area.z;
    if all(on > vec2f(0.0)) && all(on < vec2f(1.0)) {
        let top = textureSampleLevel(patch_height, sharp_clamp, on, 0.0).r;
        if top > y {
            y = top;
            grown = 1.0;
            slope = vec2f(0.0);
        } else if top < -500.0 { return; }
    }
    let up = sqrt(max(1.0 - dot(slope, slope), 0.01));
    grown *= smoothstep(0.70, 0.82, up);
    if luck.z > smoothstep(0.08, 0.75, grown) { return; }

    let at = vec3f(p.x, y - 0.02, p.y);
    let clumps = noises(p, 23.0, 0.05);
    let wide_clumps = noises(p, 71.0, 0.2);
    let short = lawn_at(p);
    let high = smoothstep(330.0, 720.0, y);
    var height = (0.20 + 0.42 * clumps.a * clumps.a + 0.34 * wide_clumps.r) * (0.65 + 0.6 * more.x);
    height *= min(mix(1.0, 0.44, short), mix(1.0, 0.24, high * 0.8)) * smoothstep(0.0, 0.6, grown);
    // The extra ones close to the eye are the low growth between the others.
    height *= mix(1.0, 0.55, saturate(rank - 1.0));
    // Blades grow out of the ground as they come closer, so slowly that nobody sees a single one do it.
    let way = saturate((limit - rank) / limit);
    height *= way;
    // Where it burned, short black stalks are left.
    let fire = fired_at(p);
    var black = 0.0;
    if fire.burned {
        black = select(smoothstep(0.3, 1.4, fire.age - 0.9 * luck.y), 1.0, fire.again);
        // Some blades live where the fire was weak.
        black *= smoothstep(-0.25, 0.10, blackened(fire) - luck.x);
    }
    if black > 0.6 && more.y > 0.80 { return; }
    height *= mix(1.0, 0.16 + 0.70 * more.z * more.z, black);
    // They bow down in front of the camera, or a single one would fill the picture.
    let aside = length(vec2f(distance(p, g.eye.xz), max(g.eye.y - y - height, 0.0)));
    height *= mix(0.2, 1.0, smoothstep(0.15, 0.85, aside));
    let reach = height + 0.2;
    if height < 0.02 || !is_seen(views[0], from_eye(at), reach) { return; }

    let far = max(rough_far, 0.1);
    let bloom = flowers(p, 0.1);
    let is_flower = more.y < bloom.a * 0.28 && black < 0.3;
    let is_straw = !is_flower && more.y > 0.965 && short < 0.5;
    var color = meadow_color(vec3f(p.x, y, p.y), 0.2) * (0.72 + 0.56 * more.z) * (0.80 + 0.40 * clumps.a);
    // Some blades are yellow.
    color = mix(color, color * mix(vec3f(1.75, 1.22, 1.0), vec3f(1.30, 1.16, 1.0), short), step(0.86, luck.z / max(smoothstep(0.08, 0.75, grown), 0.01)));
    if is_straw {
        color = vec3f(0.36, 0.29, 0.14) * (0.8 + 0.4 * more.z);
        height *= 1.45;
    }
    if is_flower { height = max(height * 1.12, 0.20 * smoothstep(0.0, 0.5, way)); }
    let share = kept(far);
    // Never thinner than most of a pixel, or it would flicker.
    var width = 0.011 * (0.7 + 0.6 * more.x) * pow(share, -0.52);
    width = max(width, 0.85 * far / g.focal * g.ahead);
    if is_straw { width *= 0.55; }
    // Short grass is a thick mat of broad blades, and none of them stands out.
    width *= mix(1.0, 1.8, short);
    color *= mix(1.0, 1.35, short);

    // Around the fire everything has dried.
    if fire.burned {
        let dry = (1.0 - black) * smoothstep(0.0, 2.0, fire.age) * step(luck.y, 0.75);
        color = mix(color, brightness(color) * vec3f(1.75, 1.12, 0.46), max(dry * 0.85, smoothstep(0.0, 0.4, black)));
    }
    // Most stalks are coal, some are only scorched, and a few turned to ash as they stand.
    var stalk = vec3f(0.009, 0.0085, 0.008);
    if more.x > 0.62 { stalk = mix(vec3f(0.050, 0.034, 0.019), vec3f(0.190, 0.128, 0.060), fract(more.x * 17.0) * smoothstep(0.62, 0.9, more.x)); }
    if more.x < 0.10 { stalk = vec3f(0.170, 0.165, 0.158); }
    color = mix(color, stalk, smoothstep(0.3, 0.8, black));
    width *= mix(1.0, 0.7, black);

    var level = 3u;
    if share > 3.0 { level = 0u; } else if share > 0.62 { level = 1u; } else if share > 0.10 { level = 2u; }
    let indices = (CORNERS[level] - 2u) * 3u;
    let slot = atomicAdd(&draws[level].indices, indices) / indices;
    if slot >= ROOM[level] { return; }
    // Neighbours bend the same way.
    let turn = fract(clumps.r * 2.0 + more.x * 0.55);
    let bend = 0.25 + 0.55 * more.z;
    var blade: Blade;
    blade.position = at;
    blade.height = height;
    blade.turn = u32(turn * 255.0) | (u32(bend * 255.0) << 8u) | (u32(clamp(width * 1000.0, 1.0, 1023.0)) << 16u) | (u32(more.y * 63.0) << 26u);
    blade.color = pack4x8unorm(vec4f(sqrt(color), select(0.0, 1.0, is_flower)));
    blade.normal = pack2x16snorm(slope);
    blade.bloom = pack4x8unorm(vec4f(sqrt(bloom.rgb * (0.75 + 0.5 * more.x)), 0.0));
    blades[FIRST[level] + slot] = blade;
}

@compute @workgroup_size(1)
fn finish() {
    var first = 0u;
    for (var i = 0u; i < 4u; i++) {
        let most = ROOM[i] * (CORNERS[i] - 2u) * 3u;
        atomicStore(&draws[i].indices, min(atomicLoad(&draws[i].indices), most));
        draws[i].instances = 1u;
        draws[i].first_index = first;
        first += most;
        draws[i].base_vertex = 0;
        draws[i].first_instance = 0u;
    }
}
