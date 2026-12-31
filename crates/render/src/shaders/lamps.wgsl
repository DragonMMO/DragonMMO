//use shared
// Light of fire on things around it. The file that uses this has `lamps`: the middle of the fire and how
// far its light reaches, one that is unused, and then for each lamp where it is, and its light.

struct Glow {
    // Light that falls on the front of a surface, and on its back.
    front: vec3f,
    behind: vec3f,
    // Where most of it comes from, for highlights.
    way: vec3f,
    all: vec3f,
}

fn glow_on(p: vec3f, n: vec3f) -> Glow {
    var glow = Glow(vec3f(0.0), vec3f(0.0), vec3f(0.0, 1.0, 0.0), vec3f(0.0));
    let reach = lamps[0].w;
    if reach <= 0.0 { return glow; }
    let far = distance(p, lamps[0].xyz) / reach;
    if far >= 1.0 { return glow; }
    var sum = vec3f(1e-6, 0.0, 0.0);
    for (var i = 1; i <= 16; i++) {
        let away = lamps[i * 2].xyz - p;
        let square_far = dot(away, away);
        let way = away * inverseSqrt(square_far + 1e-4);
        // A lamp is a ball of flames, not a point.
        let light = lamps[i * 2 + 1].rgb / (square_far + 2.0);
        // Some of its light still comes over the horizon of a surface.
        let facing = dot(n, way);
        glow.front += light * saturate((facing + 0.15) / 1.15);
        glow.behind += light * saturate(0.35 - facing * 0.65);
        glow.all += light;
        sum += way * light.r;
    }
    let much = square(1.0 - far * far * far * far);
    glow.front *= much;
    glow.behind *= much;
    glow.all *= much;
    glow.way = normalize(sum);
    return glow;
}
