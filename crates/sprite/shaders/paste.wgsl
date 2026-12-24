// Copies a picture over another one. A small one becomes large, with even squares for its pixels.
struct Frame {
    size: vec2f,
    side: f32,
    unused: f32,
    ambient: vec4f,
    // Where the first pixel of the target lies in the enlarged picture, and how many pixels one of it has.
    paste: vec4f,
}
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var picture: texture_2d<f32>;

@vertex
fn all(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(f32(index & 1u) * 4 - 1, f32(index >> 1u) * 4 - 1, 0, 1);
}
@fragment
fn paste(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let at = vec2i(floor((floor(position.xy) + frame.paste.xy) / frame.paste.z));
    return textureLoad(picture, clamp(at, vec2i(0), vec2i(textureDimensions(picture)) - 1), 0);
}
