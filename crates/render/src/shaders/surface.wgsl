// What solid things write, for lighting later.

struct Surface {
    albedo: vec3f,
    normal: vec3f,
    roughness: f32,
    occlusion: f32,
    // 0, 1/3, 2/3 or 1.
    transmission: f32,
}

struct Written {
    // Colour, and how much of the sky small dents keep out.
    @location(0) color: vec4f,
    // Normal, roughness, and light that shines through.
    @location(1) shape: vec4f,
    // The way since the last frame, as a share of the screen.
    @location(2) motion: vec2f,
}

fn write(s: Surface, motion: vec2f) -> Written {
    return Written(
        vec4f(s.albedo, s.occlusion),
        vec4f(pack_direction(s.normal) * 0.5 + 0.5, s.roughness, s.transmission),
        motion,
    );
}
