//use shared
// Light of fire on things around it. The file that uses this has `lamps`: the middle of all fire and how far
// its light reaches, how many lamps there are, and then for each one where it is and how large, and its light.

struct Glow {
    // Light that falls on the front of a surface, and on its back.
    front: vec3f,
    behind: vec3f,
    // Where most of it comes from, for highlights.
    way: vec3f,
    all: vec3f,
    // Metres to where most of it comes from.
    far: f32,
}

/// Light of fire on a surface, for eyes that are used to so much. What is close to a fire in the night is far too bright for
/// them, and would be a yellow spot without a shape.
fn bearable(light: vec3f, exposure: f32) -> vec3f {
    return light / (1.0 + max(light.r, max(light.g, light.b)) * exposure * 0.95);
}

/// Light of fire that the air throws to the eye, along so many metres of a way. That is a halo around the flames, wider for
/// large ones and in mist. It never gets far, or a single breath would be a veil over the whole night, and the stars were gone.
fn glow_along(way: vec3f, far: f32) -> vec3f {
    if lamps[0].w <= 0.0 { return vec3f(0.0); }
    var all = vec3f(0.0);
    for (var i = 1; i <= i32(lamps[1].x); i++) {
        let to = lamps[i * 2].xyz - g.eye;
        let along = dot(to, way);
        // Metres from the lamp to the way, and not less than the flames are wide.
        let beside = sqrt(max(dot(to, to) - along * along, 0.0) + 9.0 + lamps[i * 2].w);
        let halo = 64.0 + 4.0 * lamps[i * 2].w;
        let wide = halo * 2.5;
        let air = 0.000030 * g.haze * square(halo / (halo + beside * beside)) + 0.00045 * g.mist * square(wide / (wide + beside * beside));
        all += lamps[i * 2 + 1].rgb * (atan((far - along) / beside) + atan(along / beside)) / beside * air;
    }
    return all / (4.0 * PI);
}

/// Light that comes to a place in the air, from all sides.
fn glow_in(p: vec3f) -> vec3f {
    let reach = lamps[0].w;
    if reach <= 0.0 { return vec3f(0.0); }
    let far = distance(p, lamps[0].xyz) / reach;
    if far >= 1.0 { return vec3f(0.0); }
    var all = vec3f(0.0);
    for (var i = 1; i <= i32(lamps[1].x); i++) {
        let away = lamps[i * 2].xyz - p;
        all += lamps[i * 2 + 1].rgb / (dot(away, away) + 9.0 + lamps[i * 2].w);
    }
    return all * square(1.0 - far * far * far * far);
}

fn glow_on(p: vec3f, n: vec3f) -> Glow {
    var glow = Glow(vec3f(0.0), vec3f(0.0), vec3f(0.0, 1.0, 0.0), vec3f(0.0), 0.0);
    var sum = vec3f(1e-6, 0.0, 0.0);
    var metres = 0.0;
    let reach = lamps[0].w;
    if reach <= 0.0 { return glow; }
    let far = distance(p, lamps[0].xyz) / reach;
    if far >= 1.0 { return glow; }
    let much = square(1.0 - far * far * far * far);
    for (var i = 1; i <= i32(lamps[1].x); i++) {
        let away = lamps[i * 2].xyz - p;
        let square_far = dot(away, away);
        let way = away * inverseSqrt(square_far + 1e-4);
        // A lamp is a ball of flames, not a point. Some of them are larger than others.
        let light = lamps[i * 2 + 1].rgb / (square_far + 9.0 + lamps[i * 2].w) * much;
        // Some of its light still comes over the horizon of a surface.
        let facing = dot(n, way);
        glow.front += light * saturate((facing + 0.15) / 1.15);
        glow.behind += light * saturate(0.35 - facing * 0.65);
        glow.all += light;
        sum += way * light.r;
        metres += sqrt(square_far) * light.r;
    }
    glow.way = normalize(sum);
    glow.far = metres / max(glow.all.r, 1e-6);
    return glow;
}
