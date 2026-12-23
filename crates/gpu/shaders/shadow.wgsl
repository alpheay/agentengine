//! pass=shadow
// Solid objects in a shadow map whose material does not move the vertices.
#include "include/frame.wgsl"

@vertex
fn vs(@builtin(instance_index) instance: u32, @location(0) position: vec3f) -> @builtin(position) vec4f {
    let row = instances[instance].model;
    let p = vec4f(position, 1.0);
    let world = vec3f(dot(row[0], p), dot(row[1], p), dot(row[2], p)) - frame.camera;
    let at = mat3_from4(frame.view) * world;
    return frame.clip * vec4f(at + at * frame.shadow_bias / dot(at, at), 1.0);
}
