// Particles in a flat game: no fog and no shadows. Light comes from the upper left.
fn fogged(color: vec3f, point: vec3f, adds: bool) -> vec3f {
    return color;
}
fn aired(color: vec4f, point: vec3f) -> vec4f {
    return color;
}
fn into_scene(color: vec4f, shines: bool) -> vec4f {
    return color;
}
fn lamps_at(point: vec3f, normal: vec3f) -> vec3f {
    return vec3f(0.0);
}
fn sun_way() -> vec3f {
    return vec3f(-0.41, 0.71, 0.57);
}
fn lit_color(color: vec3f, normal: vec3f, point: vec3f, glow: vec3f, inside: f32, hard: bool, radius: f32) -> vec3f {
    let facing = max((dot(normal, sun_way()) + 0.5) / 1.5, 0.0);
    return color * (0.45 + 0.6 * facing * exp(-0.7 * inside));
}
