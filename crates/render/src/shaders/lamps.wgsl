//use shared
// Light of fire on things around it. The file that uses this has `lamps`: the middle of the fire and how
// far its light reaches, one that is unused, and then for each lamp where it is, and its light. First
// there are 16 for the breath of a dragon, and from the 34th on the same for what it set on fire. Those
// begin with how many there are.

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
    for (var fires = 0; fires < 2; fires++) {
        let first = fires * 34;
        let reach = lamps[first].w;
        if reach <= 0.0 { continue; }
        let far = distance(p, lamps[first].xyz) / reach;
        if far >= 1.0 { continue; }
        let much = square(1.0 - far * far * far * far);
        let count = select(i32(lamps[first + 1].x), 16, fires == 0);
        // A lamp is a ball of flames, not a point.
        let ball = select(9.0, 2.0, fires == 0);
        for (var i = 1; i <= count; i++) {
            let away = lamps[first + i * 2].xyz - p;
            let square_far = dot(away, away);
            let way = away * inverseSqrt(square_far + 1e-4);
            let light = lamps[first + i * 2 + 1].rgb / (square_far + ball) * much;
            // Some of its light still comes over the horizon of a surface.
            let facing = dot(n, way);
            glow.front += light * saturate((facing + 0.15) / 1.15);
            glow.behind += light * saturate(0.35 - facing * 0.65);
            glow.all += light;
            sum += way * light.r;
        }
    }
    glow.way = normalize(sum);
    return glow;
}
