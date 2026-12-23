// Far out the scene has its zero near the eye and moves it in steps of 1024 m, see `View::origin`.
// Materials name places in the world. What a player sees may not depend on where the zero is.

// A place in the world as a point of the scene.
fn in_scene(place: vec3f) -> vec3f {
    return place - frame.origin;
}
// A point of the scene as a place in the world. Far out this rounds to millimetres.
fn in_world(at: vec3f) -> vec3f {
    return at + frame.origin;
}
// The cell of the world that a point of the scene lies in. `size` is in whole metres.
fn world_cell(at: vec3f, size: f32) -> vec3f {
    let home = floor(frame.origin / size);
    return floor((at + (frame.origin - home * size)) / size) + home;
}
// The eye, for boxes of this extent that repeat over the whole world.
fn eye_in_box(extent: vec3f) -> vec3f {
    // Reduce the eye too. Just before the first move it can be 16 km from the zero.
    return mod3(mod3(frame.camera, extent) + mod3(frame.origin, extent), extent);
}
// The phase of a wave at a point of the scene. `turn` is a full period. Whole periods of the
// origin go first, so that the rest keeps its precision.
fn world_phase(at: vec3f, wave: vec3f, turn: f32) -> f32 {
    let base = dot(frame.origin, wave);
    return dot(at, wave) + (base - turn * round(base / turn));
}
