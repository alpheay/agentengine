//! pass=screen
// One depth sample per pixel for the materials that look behind themselves.
@group(0) @binding(0) var source: texture_depth_multisampled_2d;

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return vec4f(textureLoad(source, vec2i(at.xy), 0), 0.0, 0.0, 1.0);
}

@group(0) @binding(1) var single: texture_depth_2d;

@fragment
fn fs_single(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return vec4f(textureLoad(single, vec2i(at.xy), 0), 0.0, 0.0, 1.0);
}
