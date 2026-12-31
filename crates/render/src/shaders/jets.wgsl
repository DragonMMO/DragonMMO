// The breath of a dragon, see `jets.rs`.

/// Where one piece of a jet ends and the next one begins.
struct End {
    at: vec3f,
    // Metres from the middle to the edge.
    wide: f32,
    // Stands on the plane between both pieces.
    along: vec3f,
    // From 0 in the mouth to 1 when it has burned up.
    age: f32,
    velocity: vec3f,
    much: f32,
    // With `along` it says how the noise is turned.
    side: vec3f,
    // How large the dragon is. Less than 0 at the last end, which is round.
    size: f32,
    // Where old gas is left behind, next to how wide the jet is.
    behind: vec3f,
    // Metres along the noise.
    flown: f32,
}
