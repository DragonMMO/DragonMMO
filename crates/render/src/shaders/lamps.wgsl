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
}

fn glow_on(p: vec3f, n: vec3f) -> Glow {
    var glow = Glow(vec3f(0.0), vec3f(0.0), vec3f(0.0, 1.0, 0.0), vec3f(0.0));
    var sum = vec3f(1e-6, 0.0, 0.0);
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
    }
    glow.way = normalize(sum);
    return glow;
}
