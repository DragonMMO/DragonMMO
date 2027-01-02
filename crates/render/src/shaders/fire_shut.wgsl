// Shuts pixels in which fire and smoke already hide all that is behind them, so that nothing more is drawn there.

@group(1) @binding(0) var flames: texture_2d<f32>;

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    // As near as it gets.
    return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 1.0, 1.0);
}

@fragment
fn fragment(@builtin(position) at: vec4f) {
    if textureLoad(flames, vec2u(at.xy), 0).a < 0.985 { discard; }
}
