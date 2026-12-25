// Particles fade where they reach into something solid. It needs the depth of the solid scene at a pixel.
fn nearness_at(pixel: vec2i, view: vec3f, thick: f32) -> f32 {
    let z = textureLoad(scene_depth_texture, pixel, 0).r;
    if z <= 0.0 {
        return 1.0;
    }
    let c = frame.clip;
    var there = -c[3].z / (z + c[2].z);
    if c[2].w == 0.0 { there = (z - c[3].z) / c[2].z; }
    return smoothstep(0.0, 1.0, (view.z - there) / thick);
}
