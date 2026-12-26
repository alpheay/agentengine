// Light that spreads in the lens and in the film, for a shader with `canvas.wgsl` and `early.wgsl`. `bloom.wgsl` has made
// it when `frame.bloom` is not 0: how much of each color leaves its place.
fn has_bloom() -> bool {
    return SCENE_LIGHT && any(frame.bloom > vec3f(0.0));
}
// What a pixel keeps and what comes from around it, before the curve. All pixels together have as much light as before.
fn bloomed(held: vec3f, clip: vec4f) -> vec3f {
    if !has_bloom() {
        return held;
    }
    // The picture takes only a part of the level, see `renderer/bloom.rs`.
    let around = textureSampleLevel(early_second, linear_clamp, clip.xy * 0.5 / vec2f(textureDimensions(early_second)), 0.0);
    return held * (1.0 - frame.bloom * around.a) + around.rgb * frame.bloom;
}
