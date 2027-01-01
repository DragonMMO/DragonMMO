//use plants
//use burnt
//use mountains
// Finds what each view sees, picks a level of detail, and writes the list of draws.

@group(1) @binding(0) var<uniform> views: array<View, 5>;
@group(1) @binding(1) var<storage, read> objects: array<Object>;
@group(1) @binding(2) var<storage, read> plants: vec4u;
@group(1) @binding(3) var<storage, read> kinds: array<Kind>;
@group(1) @binding(4) var<storage, read> variants: array<Variant>;
@group(1) @binding(5) var<storage, read> batches: array<Batch>;
@group(1) @binding(6) var<storage, read_write> counts: array<atomic<u32>>;
@group(1) @binding(7) var<storage, read_write> found: array<vec2u>;
@group(1) @binding(8) var<storage, read_write> totals: array<Total, LISTS>;
@group(1) @binding(9) var<storage, read_write> draws: array<Draw>;
@group(1) @binding(10) var<storage, read_write> visible: array<vec2u>;
@group(1) @binding(11) var pyramid: texture_2d<f32>;
// Groups of up to 64 trees and rocks: the first one, and how many, with a bit for each view from bit 8 and one for
// small things after that.
@group(1) @binding(12) var<storage, read> crowds: array<vec2u>;
@group(1) @binding(13) var shade_map: texture_2d_array<f32>;

struct Total {
    // Arguments for the dispatch of `place`.
    groups: u32,
    one: u32,
    another: u32,
    found: atomic<u32>,
    draws: u32,
    triangles: u32,
    unused: vec2u,
}

struct Draw {
    indices: u32,
    instances: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

struct Range {
    // The first plant, and whether this is about plants or crowds.
    start: u32,
    plants: u32,
    // Room in the lists of each view.
    room: u32,
    // From this batch on they are pictures of trees.
    pictures: u32,
    // Metres from the camera in which large and small trees and rocks are on the card.
    large: f32,
    small: f32,
}
var<immediate> range: Range;

/// Whether the land hides a ball.
fn is_hidden(p: vec3f, radius: f32) -> bool {
    let clip = g.steady * vec4f(p, 1.0);
    let far = clip.w;
    if far < radius + 4.0 { return false; }
    let middle = clip.xy / far * vec2f(0.5, -0.5) + 0.5;
    let reach = radius * g.focal / (far - radius) / g.size;
    let low = saturate(middle - reach);
    let high = saturate(middle + reach);
    let wide = (high - low) * vec2f(textureDimensions(pyramid));
    let level = ceil(log2(max(max(wide.x, wide.y), 1.0)));
    let a = textureSampleLevel(pyramid, sharp_clamp, low, level).r;
    let b = textureSampleLevel(pyramid, sharp_clamp, vec2f(high.x, low.y), level).r;
    let c = textureSampleLevel(pyramid, sharp_clamp, vec2f(low.x, high.y), level).r;
    let d = textureSampleLevel(pyramid, sharp_clamp, high, level).r;
    return g.near / (far - radius) < min(min(a, b), min(c, d));
}

/// Whether the shadow of a ball can fall on anything in the picture. `later` says how many frames the
/// map will be in use, in which the camera may turn.
fn is_needed(p: vec3f, radius: f32, later: f32) -> bool {
    let top = p + vec3f(0.0, radius, 0.0) + g.eye;
    if land_has(top.xz, 0.0) {
        // What stands in the shadow of a mountain throws none.
        let shade = mountains(top.xz);
        if top.y < shade.r - shade.g { return false; }
    }
    let end = p - g.to_light * min(shadow_reach() / max(length(g.to_light.xz), 0.05), max(top.y, 0.0) / max(g.to_light.y, 0.02));
    let room = radius + 1.0 + later * 0.06 * length(p);
    for (var i = 0; i < 5; i++) {
        let side = views[0].sides[i];
        if max(dot(side.xyz, p), dot(side.xyz, end)) + side.w < -room { return false; }
    }
    return true;
}

@compute @workgroup_size(64)
fn find(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) i: u32) {
    var index = range.start + group.x * 64u + i;
    var views_near = 255u;
    var reach = 0.0;
    if range.plants == 0u {
        let crowd = crowds[group.x];
        if i >= (crowd.y & 255u) { return; }
        index = crowd.x + i;
        views_near = (crowd.y >> 8u) & 255u;
        reach = select(range.large, range.small, (crowd.y >> 16u) == 1u);
    } else if group.x * 64u + i >= plants.w { return; }
    let object = objects[index];
    let kind = kinds[object.what & 0xffffu];
    let luck = object.what >> 16u;
    let radius = kind.radius * object.scale;
    let p = from_eye(object.position + vec3f(object.lean_x, 1.0, object.lean_z) * kind.middle * object.scale);
    let far = detail_far(p);
    // They thin out where there are none on the card any more.
    var there = 1.0;
    if range.plants == 0u { there = thinned(far, reach); }
    if there == 0.0 { return; }
    var variant = variants[kind.first];
    for (var i = 1u; i < kind.variants && luck >= variant.limit; i++) {
        variant = variants[kind.first + i];
    }
    // Levels change at a different distance for each tree, so a wood doesn't change in one line.
    let spread = 0.75 + 0.5 * fract(f32(luck) * 0.618034);
    for (var v = 0u; v < VIEWS; v++) {
        if (views_near & (1u << v)) == 0u { continue; }
        let view = views[v];
        if !is_seen(view, p, radius) { continue; }
        if v > 0u && !is_needed(p, radius, f32(max(v, 2u) - 2u) * 2.0) { continue; }
        let size = 2.0 * radius * view.pixels / select(1.0, max(far, 0.5), view.pictures > 0.0);
        if size < view.smallest { continue; }
        // Small plants only throw shadows near the camera.
        if v > 1u && range.plants == 1u || v > 0u && kind.shadow == 0u { continue; }
        if v == 0u && is_hidden(p, radius) { continue; }
        var wanted = size * size * 0.45 * view.density * spread;
        // Soft shadows don't need more, except those right around the camera.
        // With a low sun many trees stand behind each other in the map, and their shadows are softer.
        if v > 0u { wanted = min(wanted, select(2600.0, 6000.0, v == 1u)) * mix(0.25, 1.0, smoothstep(0.03, 0.30, g.to_light.y)); }
        let tree = variant.far != NONE;
        // The land behind cliffs throws nearly the same shadows as they do.
        if v > 2u && !tree && size < 40.0 { continue; }
        // How far a tree is past the size where a picture takes over.
        var past = 0.0;
        var begin_picture = 1.0;
        if tree && v == 0u {
            // Right in front of the camera a picture looks flat, so small trees wait longer.
            let own = 0.9 + 0.2 * fract(f32(luck) * 0.618034);
            // Pictures show few branches, and those of a bare tree are all there is to see.
            let bare = select(1.0, 0.5, burnt_tree(index) > 0u);
            past = bare * own * min(view.pictures / size, far / (PICTURE_NEAR * clamp(view.pixels / 940.0, 0.8, 1.0)));
            begin_picture = min(BEGIN_PICTURE, max(1.0 - FADE * past / far, 0.4));
            // From where the picture begins to show, the mesh stays as it is.
            wanted *= square(max(past / begin_picture, 1.0));
        }
        var level = 0u;
        var much = 0.0;
        // How much there is where this level has just taken over from the one before it.
        var start = 0.0;
        while level + 1u < variant.levels {
            // Trees keep finer leaves in the picture, and their shadows make do with coarser ones. With less
            // than this, steps of trees close by are seen in `tools pops`, and more only costs time.
            let before = much;
            much = batches[variant.first + level].triangles / (wanted * select(2.0, 1.5, tree && v == 0u));
            start = select(0.0, much / max(before, 0.001), level > 0u);
            if much <= 1.0 { break; }
            level++;
            if level + 1u == variant.levels { much = 0.0; }
        }
        let batch = variant.first + level;
        if v > 0u {
            let coarse = tree && batches[variant.first + variant.levels - 1u].triangles > wanted * 2.0;
            add(v, entry(index, select(batch, variant.far, coarse), 0.0, 1.0));
            continue;
        }
        // Detail changes slowly: for a part of the way both are there, and share the pixels.
        let picture = saturate((past - begin_picture) / (1.0 - begin_picture));
        // Over at least so many metres, but never before this level is there alone.
        let long = square(max(1.0 - FADE * sqrt(much) / max(far, 0.5), 0.0));
        let soon = select(select(BEGIN_ROCK, BEGIN, tree), BEGIN_SMALL, range.plants == 1u);
        let begin = min(max(min(soon, long), start), 0.95);
        let next = saturate((much - begin) / (1.0 - begin));
        // The smallest things thin out before they are gone.
        let all = saturate((size / view.smallest - 1.0) * 2.0) * there;
        if picture == 1.0 && all == 1.0 { add(0u, entry(index, variant.far, 0.0, 1.0)); }
        else if picture == 0.0 && next == 0.0 && all == 1.0 {
            // Leaves get their outlines there.
            add(select(0u, CHANGING, tree), entry(index, batch, 0.0, 1.0));
        }
        else {
            let split = picture + (1.0 - picture) * next;
            if picture > 0.0 { add(CHANGING, entry(index, variant.far, 0.0, picture * all)); }
            if split > picture { add(CHANGING, entry(index, batch + 1u, picture * all, split * all)); }
            if split < 1.0 { add(CHANGING, entry(index, batch, split * all, all)); }
        }
    }
}

// Where the next detail begins to show, as a share of the way to where it has taken over.
// Small plants are close, where a second of flight changes a lot.
const BEGIN: f32 = 0.7;
const BEGIN_SMALL: f32 = 0.25;
// Rocks have many levels, and thousands of them are in the picture. Both levels are drawn while they change.
const BEGIN_ROCK: f32 = 0.9;
const BEGIN_PICTURE: f32 = 0.84;
// Metres that a change takes at least: a quarter of a second of fast flight.
const FADE: f32 = 10.0;
// Metres from the camera where pictures of trees begin at the earliest.
const PICTURE_NEAR: f32 = 45.0;

fn add(list: u32, one: vec2u) {
    let slot = atomicAdd(&totals[list].found, 1u);
    if slot >= range.room { return; }
    found[list * range.room + slot] = one;
    atomicAdd(&counts[list * MOST_BATCHES + (one.x & (MOST_BATCHES - 1u))], 1u);
}

// 64 threads take 32 batches each. The first one adds up where each of them begins.
const EACH: u32 = MOST_BATCHES / 64u;
// How many things, draws, triangles, and pictures.
var<workgroup> sums: array<vec4u, 64>;

/// Gives each batch its part of the list of visible things.
@compute @workgroup_size(64)
fn order(@builtin(workgroup_id) id: vec3u, @builtin(local_invocation_index) thread: u32) {
    let v = id.x;
    let start = thread * EACH;
    let end = min(start + EACH, arrayLength(&batches));
    var own = vec4u(0u);
    for (var b = start; b < end; b++) {
        let count = atomicLoad(&counts[v * MOST_BATCHES + b]);
        if b >= range.pictures { own += vec4u(count, 0u, count * 2u, count); }
        else if count > 0u { own += vec4u(count, 1u, count * u32(batches[b].triangles), 0u); }
    }
    sums[thread] = own;
    workgroupBarrier();
    if thread == 0u {
        var sum = vec4u(0u);
        for (var i = 0u; i < 64u; i++) {
            let next = sums[i];
            sums[i] = sum;
            sum += next;
        }
        // All pictures are one draw: corners, instances, first corner and first instance. They come last.
        draws[v * MOST_BATCHES + MOST_BATCHES - 1u] = Draw(sum.w * 6u, 1u, (v * range.room + sum.x - sum.w) * 6u, 0, 0u);
        totals[v].groups = (min(atomicLoad(&totals[v].found), range.room) + 63u) / 64u;
        totals[v].one = 1u;
        totals[v].another = 1u;
        totals[v].draws = sum.y;
        totals[v].triangles = sum.z;
    }
    workgroupBarrier();
    var first = sums[thread].x;
    var n = sums[thread].y;
    for (var b = start; b < end; b++) {
        let slot = v * MOST_BATCHES + b;
        let count = atomicLoad(&counts[slot]);
        if b < range.pictures && count > 0u {
            let batch = batches[b];
            draws[v * MOST_BATCHES + n] = Draw(batch.indices, count, batch.first_index, batch.base_vertex, v * range.room + first);
            n++;
        }
        // From here on it counts where the next one goes.
        atomicStore(&counts[slot], first);
        first += count;
    }
}
