//! pass=post early=half
// The last step of a picture: glow around what is bright, exposure, contrast, saturation and a vignette.
#include "include/canvas.wgsl"
#include "include/early.wgsl"

struct Material {
    exposure: f32,
    contrast: f32,
    saturation: f32,
    vignette: f32,
    glow: f32,
    // The brightness from which something glows.
    threshold: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

fn bright(uv: vec2f, level: f32) -> vec3f {
    let color = textureSampleLevel(scene_color_texture, linear_mipmap_clamp, uv, level).rgb;
    let peak = max(max(color.r, color.g), color.b);
    return color * smoothstep(materials[MATERIAL].threshold, 1.05, peak);
}
fn glow(uv: vec2f) -> vec3f {
    return (bright(uv, 1.5) + bright(uv, 3.0) + bright(uv, 4.5)) * materials[MATERIAL].glow / 3.0;
}

fn fragment() {
    let m = materials[MATERIAL];
    var color = textureLoad(scene_color_texture, vec2i(FRAGCOORD.xy), 0).rgb;
    if m.glow > 0.0 {
        var light: vec3f;
        if EARLY {
            light = early_smooth(FRAGCOORD).rgb;
        } else {
            light = glow(UV);
        }
        color += light * (1.0 - clamp(color, vec3f(0.0), vec3f(1.0)));
    }
    color = (color * exp2(m.exposure) - 0.5) * m.contrast + 0.5;
    color = mix(vec3f(dot(color, vec3f(0.299, 0.587, 0.114))), color, m.saturation);
    let edge = UV - 0.5;
    color *= 1.0 - m.vignette * 2.0 * dot(edge, edge);
    COLOR = vec4f(clamp(color, vec3f(0.0), vec3f(1.0)), 1.0);
}

@fragment
fn fs_half(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return vec4f(glow(at.xy * 2.0 * frame.pixel), 1.0);
}
