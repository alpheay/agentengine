fn nearness(clip: vec4f, view: vec3f, thick: f32) -> f32 {
    return nearness_at(vec2i(clip.xy), view, thick);
}
