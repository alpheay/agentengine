//! pass=screen
// One level of the blurred pyramid the lens effect takes its glow from.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smooth_clamp: sampler;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> Varyings {
    let at = vec2f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0);
    return Varyings(vec4f(at, 0.0, 1.0), vec2f(at.x, -at.y) * 0.5 + 0.5);
}

fn tap(uv: vec2f) -> vec4f { return textureSampleLevel(source, smooth_clamp, uv, 0.0); }

@fragment
fn fs(in: Varyings) -> @location(0) vec4f {
    // Offsets count pixels of the smaller level.
    let p = 1.0 / vec2f(textureDimensions(source) / 2u);
    let inner = tap(in.uv + p * vec2f(-0.5, -0.5)) + tap(in.uv + p * vec2f(0.5, -0.5))
        + tap(in.uv + p * vec2f(-0.5, 0.5)) + tap(in.uv + p * vec2f(0.5, 0.5));
    let corners = tap(in.uv + p * vec2f(-1.0, -1.0)) + tap(in.uv + p * vec2f(1.0, -1.0))
        + tap(in.uv + p * vec2f(-1.0, 1.0)) + tap(in.uv + p * vec2f(1.0, 1.0));
    let edges = tap(in.uv + p * vec2f(0.0, -1.0)) + tap(in.uv + p * vec2f(-1.0, 0.0))
        + tap(in.uv + p * vec2f(1.0, 0.0)) + tap(in.uv + p * vec2f(0.0, 1.0));
    return inner * 0.125 + (corners + edges * 2.0 + tap(in.uv) * 4.0) * 0.03125;
}
