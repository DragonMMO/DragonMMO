//use faces
//use surface
//use burnt
// Draws far trees as pictures. Three of them mix, and their depth moves each pixel to where it
// belongs, so they turn like the real thing.

@group(1) @binding(0) var<storage, read> objects: array<Object>;
@group(1) @binding(1) var<storage, read> batches: array<Batch>;
@group(1) @binding(2) var<storage, read> visible: array<vec2u>;
@group(1) @binding(3) var face_color: texture_2d_array<f32>;
@group(1) @binding(4) var face_shape: texture_2d_array<f32>;
// How much wood covers, and that times its depth, see `bare.rs`.
@group(1) @binding(5) var bare_faces: texture_2d_array<f32>;

var<immediate> view: vec2u;

struct Seen {
    @builtin(position) clip: vec4f,
    // Place in each picture, and how far depth moves it.
    @location(0) a: vec4f,
    @location(1) b: vec4f,
    @location(2) c: vec4f,
    // How much nearer to the camera than the flat picture each one is.
    @location(3) lift: vec3f,
    @location(4) now: vec4f,
    @location(5) before: vec4f,
    @location(6) @interpolate(flat) shares: vec3f,
    // Metres to the camera for the whole depth in each picture.
    @location(7) @interpolate(flat) deep: vec3f,
    @location(8) @interpolate(flat) faces: vec3u,
    // Layer, level of detail, and dryness.
    @location(9) @interpolate(flat) look: vec3f,
    // Sine and cosine of the yaw, lean of the depth, and scale.
    @location(10) @interpolate(flat) turn: vec4f,
    @location(11) @interpolate(flat) share: u32,
    // The place in the world, and that in `burnt_trees`, or 0.
    @location(12) world: vec4f,
}

const CORNERS = array<vec2f, 6>(
    vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0),
    vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
);

struct Placed {
    away: vec3f,
    seen: Seen,
}

/// `to_camera` is the way from the tree to who looks at it, or 0 for the camera.
fn place(i: u32, to_camera: vec3f) -> Placed {
    let one = visible[i / 6u];
    let batch = batches[one.x & (MOST_BATCHES - 1u)];
    let object = objects[one.x >> BATCH_BITS];
    let size = box_of(batch);
    let s = sin(object.yaw);
    let c = cos(object.yaw);
    let lean = vec3f(object.lean_x, 1.0, object.lean_z);
    let middle = from_eye(object.position + lean * size.middle * object.scale);
    let far = length(middle);
    let out = select(to_camera, -middle / far, all(to_camera == vec3f(0.0)));
    let d = vec3f(out.x * c - out.z * s, out.y, out.x * s + out.z * c);
    let axes = axes_for(d);
    // From the side it is as high as the tree, and from above as deep as it is wide.
    let flat_part = length(d.xz);
    let high = batch.span.y * 0.5 * flat_part + size.half.x * abs(d.y);
    let corner = CORNERS[i % 6u] * vec2f(size.half.x, min(high, size.half.y)) * 1.01;
    let q = axes.right * corner.x + axes.up * corner.y;

    var seen: Seen;
    let at = clamp(face_at(d), vec2f(0.0), vec2f(FACES - 1.001));
    let low = floor(at);
    let f = at - low;
    let side = select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), f.x > f.y);
    // Mostly the best picture, so leaves stay sharp.
    var shares = vec3f(1.0 - max(f.x, f.y), abs(f.x - f.y), min(f.x, f.y));
    shares *= shares * shares;
    seen.shares = shares / (shares.x + shares.y + shares.z);
    let which = array<vec2f, 3>(low, low + side, low + 1.0);
    for (var k = 0; k < 3; k++) {
        let face = face_axes(which[k]);
        let facing = max(dot(d, face.out), 0.2);
        let lift = -dot(q, face.out) / facing;
        let x = q + d * lift;
        let uv = vec2f(dot(x, face.right), -dot(x, face.up)) / size.half * 0.5 + 0.5;
        let shift = vec2f(dot(d, face.right), -dot(d, face.up)) / size.half * 0.5 * size.ball / facing;
        let packed = vec4f(uv, shift);
        if k == 0 { seen.a = packed; } else if k == 1 { seen.b = packed; } else { seen.c = packed; }
        seen.lift[k] = lift * object.scale;
        seen.deep[k] = size.ball / facing * object.scale;
        seen.faces[k] = u32(which[k].x) | (u32(which[k].y) << 8u);
    }
    let turned = vec3f(q.x * c + q.z * s, q.y, q.z * c - q.x * s);
    let away = middle + vec3f(turned.x + object.lean_x * q.y, q.y, turned.z + object.lean_z * q.y) * object.scale;
    let luck = object.what >> 16u;
    let texels = FACE_SIDE * far / (2.0 * size.half.y * object.scale * g.focal);
    let dry = dryness(object.position.xz) * 0.55 + f32(luck) / 65535.0 * 0.45;
    seen.look = vec3f(f32(batch.indices), log2(max(texels, 0.5)) - 0.4, dry);
    seen.share = one.y;
    seen.world = vec4f(away + g.eye, f32(burnt_tree(one.x >> BATCH_BITS)));
    seen.turn = vec4f(s, c, dot(vec4f(g.steady[0].w, g.steady[1].w, g.steady[2].w, 0.0).xyz, out), object.scale);
    return Placed(away, seen);
}

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> Seen {
    let placed = place(i, vec3f(0.0));
    var seen = placed.seen;
    seen.clip = g.clip * vec4f(placed.away, 1.0);
    seen.now = g.steady * vec4f(placed.away, 1.0);
    seen.before = g.before * vec4f(placed.away, 1.0);
    // The depth of its nearest leaf, with a little more. `fragment` only ever moves it back from there, so
    // the card can leave out early what is hidden.
    let front = max(seen.now.w + seen.turn.z * front_of(seen) * 1.1, 0.5);
    seen.clip.z = g.near / front * seen.clip.w;
    return seen;
}

/// How many metres nearer than the flat picture a leaf can be.
fn front_of(seen: Seen) -> f32 {
    let all = seen.lift + seen.deep;
    return max(max(all.x, all.y), all.z);
}

struct Cast {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    // Layer, level of detail, and metres to the light for the whole depth in the picture.
    @location(1) @interpolate(flat) look: vec4f,
    @location(2) lift: f32,
    // As in `Seen`.
    @location(3) world: vec4f,
}

/// Whether the leaves around a place in a picture have burned, so that the picture without them counts.
fn is_bare(world: vec4f, at: vec2f) -> bool {
    if world.w < 0.5 { return false; }
    return tree_age(u32(world.w + 0.5), world.xyz) > 0.4 + 1.7 * noises(at, 0.37, 0.0).b;
}

@vertex
fn shadow(@builtin(vertex_index) i: u32) -> Cast {
    let placed = place(i, g.to_light);
    let seen = placed.seen;
    // The best picture of the three.
    var uv = seen.a.xy;
    var face = seen.faces.x;
    var lift = vec2f(seen.lift.x, seen.deep.x);
    if seen.shares.y > seen.shares.x && seen.shares.y >= seen.shares.z {
        uv = seen.b.xy;
        face = seen.faces.y;
        lift = vec2f(seen.lift.y, seen.deep.y);
    } else if seen.shares.z > seen.shares.x {
        uv = seen.c.xy;
        face = seen.faces.z;
        lift = vec2f(seen.lift.z, seen.deep.z);
    }
    let one = visible[i / 6u];
    let size = box_of(batches[one.x & (MOST_BATCHES - 1u)]);
    let texels = FACE_SIDE * g.shadow_texel[view.x] / (2.0 * size.half.y * seen.turn.w);
    let at = (vec2f(f32(face & 255u), f32(face >> 8u)) + uv) / FACES;
    return Cast(g.shadow_clip[view.x] * vec4f(placed.away, 1.0), at, vec4f(seen.look.x, log2(max(texels, 1.0)), lift.y, 0.0), lift.x, seen.world);
}

/// With its depth, so crowns have shade within them.
@fragment
fn silhouette(seen: Cast) -> @builtin(frag_depth) f32 {
    let layer = u32(seen.look.x);
    let level = min(seen.look.y, 5.0);
    var deep = 0.0;
    if is_bare(seen.world, seen.uv) {
        let wood = textureSampleLevel(bare_faces, smooth_clamp, seen.uv, layer, max(level - 0.6, 0.0)).rg;
        if wood.r < 0.05 + 0.6 * grain(seen.clip.xy) { discard; }
        deep = wood.g / wood.r * 2.0 - 1.0;
    } else {
        if textureSampleLevel(face_color, smooth_clamp, seen.uv, layer, level).a < 0.42 { discard; }
        deep = textureSampleLevel(face_shape, smooth_clamp, seen.uv, layer, level).z * 2.0 - 1.0;
    }
    return saturate(seen.clip.z + (seen.lift + deep * seen.look.z - g.shadow_texel[view.x]) / g.shadow_depth[view.x]);
}

struct Deep {
    @location(0) color: vec4f,
    @location(1) shape: vec4f,
    @location(2) motion: vec2f,
    @builtin(frag_depth) depth: f32,
}

/// Black branches without leaves. Their pictures have fewer pixels than the others.
fn bare(seen: Seen, layer: u32) -> Deep {
    let level = max(seen.look.y - 0.58, 0.0);
    var places = array<vec4f, 3>(seen.a, seen.b, seen.c);
    var cover = 0.0;
    var lift = 0.0;
    for (var k = 0; k < 3; k++) {
        let face = vec2f(f32(seen.faces[k] & 255u), f32(seen.faces[k] >> 8u));
        let edge = 0.6 / 128.0 * exp2(min(level, 3.0));
        var uv = clamp(places[k].xy, vec2f(edge), vec2f(1.0 - edge));
        let first = textureSampleLevel(bare_faces, smooth_clamp, (face + uv) / FACES, layer, level + 2.0).rg;
        uv = clamp(places[k].xy + places[k].zw * (first.g / max(first.r, 0.001) * 2.0 - 1.0) * step(0.001, first.r), vec2f(edge), vec2f(1.0 - edge));
        let wood = textureSampleLevel(bare_faces, smooth_clamp, (face + uv) / FACES, layer, level).rg;
        cover += wood.r * seen.shares[k];
        lift += (seen.lift[k] * wood.r + (wood.g * 2.0 - wood.r) * seen.deep[k]) * seen.shares[k];
    }
    if cover < 0.04 + 0.75 * grain(seen.clip.xy) { discard; }
    if !has_pixel(seen.clip.xy, seen.share) { discard; }
    lift /= cover;
    var s: Surface;
    s.albedo = vec3f(0.030, 0.026, 0.023);
    s.normal = normalize(normalize(g.eye - seen.world.xyz) + vec3f(0.0, 0.5, 0.0));
    s.roughness = 0.9;
    s.occlusion = 0.8;
    let written = write(s, moved(seen.now, seen.before));
    return Deep(written.color, written.shape, written.motion, g.near / max(seen.now.w + seen.turn.z * lift, 0.5));
}

@fragment
@early_depth_test(less_equal)
fn fragment(seen: Seen) -> Deep {
    let layer = u32(seen.look.x);
    let level = min(seen.look.y, 5.0);
    var color = vec4f(0.0);
    var shape = vec4f(0.0);
    var lift = 0.0;
    var sum = 0.0;
    var local = vec3f(0.0);
    var places = array<vec4f, 3>(seen.a, seen.b, seen.c);
    if is_bare(seen.world, seen.a.xy * 0.125) { return bare(seen, layer); }
    for (var k = 0; k < 3; k++) {
        let share = seen.shares[k];
        // Small ones need only the best picture.
        if share < 0.04 || (level > 3.0 && share < max(max(seen.shares.x, seen.shares.y), seen.shares.z)) { continue; }
        let face = vec2f(f32(seen.faces[k] & 255u), f32(seen.faces[k] >> 8u));
        let edge = 0.5 / FACE_SIDE * exp2(min(level, 3.0));
        var uv = clamp(places[k].xy, vec2f(edge), vec2f(1.0 - edge));
        let first = textureSampleLevel(face_shape, smooth_clamp, (face + uv) / FACES, layer, max(level, 1.0)).z * 2.0 - 1.0;
        uv = clamp(places[k].xy + places[k].zw * first, vec2f(edge), vec2f(1.0 - edge));
        let c = textureSampleLevel(face_color, smooth_clamp, (face + uv) / FACES, layer, level);
        let h = textureSampleLevel(face_shape, smooth_clamp, (face + uv) / FACES, layer, level);
        let weight = share * (c.a + 0.001);
        color += vec4f(c.rgb * weight, c.a * share);
        shape += h * weight;
        let axes = face_axes(face);
        let flat = h.xy * 2.0 - 1.0;
        local += (axes.right * flat.x + axes.up * flat.y + axes.out * sqrt(max(1.0 - dot(flat, flat), 0.0))) * weight;
        lift += (seen.lift[k] + (h.z * 2.0 - 1.0) * seen.deep[k]) * weight;
        sum += weight;
    }
    let shares = select(1.0, max(max(seen.shares.x, seen.shares.y), seen.shares.z), level > 3.0);
    let noise = grain(seen.clip.xy);
    if color.a / shares < 0.25 + 0.42 * noise { discard; }
    if !has_pixel(seen.clip.xy, seen.share) { discard; }
    color /= sum;
    shape /= sum;
    lift /= sum;

    let n = normalize(vec3f(local.x * seen.turn.y + local.z * seen.turn.x, local.y, local.z * seen.turn.y - local.x * seen.turn.x));
    let leaf = smoothstep(0.42, 0.58, shape.w);
    var s: Surface;
    s.albedo = color.rgb * mix(vec3f(1.0), mix(vec3f(1.05, 1.56, 0.78), vec3f(1.66, 1.72, 0.68), seen.look.z), leaf);
    s.normal = n;
    s.roughness = 0.7;
    s.occlusion = saturate(select(shape.w, shape.w - 0.5, leaf > 0.5) * 2.0);
    s.transmission = 0.34 * leaf;
    if seen.world.w > 0.5 {
        let age = tree_age(u32(seen.world.w + 0.5), seen.world.xyz);
        s.albedo = mix(s.albedo, brightness(s.albedo) * vec3f(1.9, 1.05, 0.40), smoothstep(-1.6, 0.0, age) * leaf);
        s.albedo *= mix(1.0, 0.14, smoothstep(0.0, 1.0, age));
        if age > 0.2 { s.transmission = 0.0; }
    }
    let motion = moved(seen.now, seen.before);
    let written = write(s, motion);
    return Deep(written.color, written.shape, written.motion, g.near / max(seen.now.w + seen.turn.z * lift, 0.5));
}
