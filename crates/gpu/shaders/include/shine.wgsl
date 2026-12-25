// Whether something shines, from 0 to 1. A full color does before a white does: a red lamp, but not a bright sky.
fn shine(color: vec3f) -> f32 {
    let peak = max(max(color.r, color.g), color.b);
    let least = min(min(color.r, color.g), color.b);
    return smoothstep(0.94, 1.0, peak + 0.08 * (peak - least) / max(peak, 0.01));
}
