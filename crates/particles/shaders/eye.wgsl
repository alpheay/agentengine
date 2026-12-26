// The camera of the picture looks at the particles. `cast.wgsl` has the same functions for a light.

fn item(instance: u32) -> u32 {
    return order[order[show.index] + instance] & 0xfffffu;
}
// The list in `order` has only those that are.
fn exists(p: Particle) -> bool {
    return true;
}
fn on_screen(view: vec3f) -> vec4f {
    return eye.clip * vec4f(view, 1.0);
}
// The way from a point to the camera.
fn to_eye(view: vec3f) -> vec3f {
    return select(unit(-view, vec3f(0.0, 0.0, 1.0)), vec3f(0.0, 0.0, 1.0), eye.clip[2].w == 0.0);
}
// The right and the up of a picture that faces the camera.
fn faces_eye(center: vec3f) -> mat2x3f {
    return mat2x3f(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0));
}
// An axis of the world in the view.
fn world_axis(i: u32) -> vec3f {
    return eye.view[i].xyz;
}
// Near to the camera and far away from it.
fn fade_at(view: vec3f) -> f32 {
    let d = length(view);
    var part = 1.0;
    if kind.fade.y > 0.0 { part *= smoothstep(kind.fade.x, max(kind.fade.y, kind.fade.x + 1e-4), d); }
    if kind.fade.w > 0.0 { part *= 1.0 - smoothstep(kind.fade.z, max(kind.fade.w, kind.fade.z + 1e-4), d); }
    return part;
}
// Half of a width as it is drawn.
fn wide(half: f32, center: vec3f) -> f32 {
    return half;
}
