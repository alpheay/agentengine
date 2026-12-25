// The picture has half as many pixels as the scene and lies somewhere in a texture, so the place comes from the point.
// Of the four pixels of the scene under a small one this is the last, as in `halves.wgsl` of the renderer.
fn nearness(clip: vec4f, view: vec3f, thick: f32) -> f32 {
    let size = vec2f(textureDimensions(scene_depth_texture));
    let at = eye.clip * vec4f(view, 1.0);
    let pixel = (at.xy / at.w * vec2f(0.5, -0.5) + 0.5) * size + 0.5;
    return nearness_at(vec2i(clamp(pixel, vec2f(0.0), size - 1.0)), view, thick);
}
