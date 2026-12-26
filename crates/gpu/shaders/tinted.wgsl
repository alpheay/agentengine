//! pass=transparent blend=none cull=back depth=write reads=scene
// Colored glass, ice or crystal, with every picture that `include/rich.wgsl` knows. It bends what is behind it, and
// blurs it where it is rough.
#include "include/rich.wgsl"

fn blow(paint: f32) {}

// The solid scene behind the glass, as light. What stands before the glass is left out.
fn behind(uv: vec2f, away: vec2f, depth: f32) -> vec4f {
    let at = uv + away;
    if any(at != saturate(at)) || scene_depth(at).r > depth {
        return vec4f(0.0);
    }
    return vec4f(scene_light(at), 1.0);
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    let m = materials[MATERIAL];
    // No light of its own: a part of that is where a solid surface has no use for the alpha.
    rich_surface(in);
    let alpha = in.mesh_color.a * m.tint.a;
    var out = soft_surface(vec3f(0.0));
    let color = surface_exit(out).rgb;
    let rim = pow(1.0 - saturate(dot(NORMAL, VIEW)), 3.0);
    let bright = shown_color(color);
    let shine = saturate(max(bright.r, max(bright.g, bright.b)) - 0.75) * 2.0;
    let seen = saturate(alpha + rim * 0.35 + shine);

    let shape = vec2f(frame.clip[0].x, frame.clip[1].y) * vec2f(0.5, -0.5);
    let distance = max(-VERTEX.z, 0.05);
    let away = -(NORMAL.xy - VIEW.xy * dot(NORMAL, VIEW)) * m.bend * 0.25 * shape / max(distance, 1.0);
    let haze = shape * (saturate(ROUGHNESS - 0.08) * 0.35 / max(distance, 1.0));
    var sum = behind(SCREEN_UV, away, FRAGCOORD.z);
    if haze.x > frame.pixel.x {
        for (var i = 0; i < 8; i++) {
            sum += behind(SCREEN_UV, away + quad_disc(i, 8) * haze, FRAGCOORD.z);
        }
    }
    if sum.a == 0.0 {
        sum = vec4f(scene_light(SCREEN_UV), 1.0);
    }
    if SCENE_LIGHT {
        // Four neighbours have looked at a quarter of the points each. Light above white shows that as a grid of dots.
        // Pictures without a tone have always had a fainter one, and stay as they are.
        let own = sum.rgb / sum.a;
        let mean = vec3f(quad_mean(own.r), quad_mean(own.g), quad_mean(own.b));
        sum = vec4f(select(own, mean, haze.x > frame.pixel.x), 1.0);
    }
    // Light that goes through takes the color of the glass, more of it where the glass is less clear.
    let paint = srgb_to_linear(ALBEDO);
    let stain = mix(vec3f(1.0), paint / max(max(paint.r, max(paint.g, paint.b)), 1e-3), saturate(0.35 + alpha));
    var through = sum.rgb / sum.a * stain;
    if AIR != 0u {
        // The air before the glass is in that picture too, and does not go through it.
        through = HAZE + max(sum.rgb / sum.a - HAZE, vec3f(0.0)) * stain;
    }
    out.color = mix(through, scene_to_light(color), seen);
    out.alpha = 1.0;
    return surface_exit(out);
}
