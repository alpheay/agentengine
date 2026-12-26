// Soft light for a scene that nobody has tuned: a sun whose shadows are sharp where things touch and soft
// further away, light from above that is weaker below, and highlights that never burn out.
//
// `lit()` gives everything but the sun. The view has to pass the sun as its fill light, which no surface
// receives by itself, and a sun without energy that only casts the shadows.
#include "lighting.wgsl"

// Four neighbouring pixels share one spiral of points, a quarter each, and then take the mean of what they
// found. That gives four times the points without grain, and equal scenes give equal pictures.
fn quad_disc(i: i32, count: i32) -> vec2f {
    let pixel = vec2i(FRAGCOORD.xy) & vec2i(1);
    let n = f32(i * 4 + pixel.x + pixel.y * 2);
    return sqrt((n + 0.5) / f32(count * 4)) * vec2f(cos(n * 2.39996323), sin(n * 2.39996323));
}

fn quad_mean(value: f32) -> f32 {
    let side = 0.5 - vec2f(vec2i(FRAGCOORD.xy) & vec2i(1));
    let row = value + side.x * dpdxFine(value);
    return row + side.y * dpdyFine(row);
}

// How much of the sun is seen. `place` leads into one of the two maps, `first` and `last` are its rows.
fn soft_map(place: mat4x4f, rows: vec2f, normal: vec3f) -> f32 {
    // Lengths of a metre in the map. Depth is 1 next to the sun.
    let metre = vec3f(length(vec3f(place[0].x, place[1].x, place[2].x)),
                      length(vec3f(place[0].y, place[1].y, place[2].y)),
                      length(vec3f(place[0].z, place[1].z, place[2].z)));
    let size = vec2f(textureDimensions(shadow_atlas));
    let texel = 1.0 / (metre.x * size.x);
    let start = VERTEX + normal * texel;
    let at = (place * vec4f(start, 1.0)).xyz;
    // The surface goes on beside this point, and rises towards the sun or falls away from it. Only what stands
    // above it is in the way: without this a flat floor speckles itself.
    let facing = (place * vec4f(normal, 0.0)).xyz / metre;
    let tilt = -facing.xy / max(facing.z, 0.2);
    let rise = tilt / metre.xy * metre.z;
    let margin = (0.02 + texel * length(tilt)) * metre.z;
    // Look for what stands in the way. The sun is a wide one: 5 degrees.
    const WIDE = 0.09;
    let reach = clamp(0.5, 3.0 * texel, 24.0 * texel);
    var blocked = 0.0;
    var gap = 0.0;
    for (var i = 0; i < 10; i++) {
        let away = quad_disc(i, 10) * reach * metre.xy;
        let uv = at.xy + away;
        let limited = vec2f(uv.x, clamp(uv.y, rows.x, rows.y));
        let ahead = textureLoad(shadow_atlas, vec2i(limited * size), 0) - at.z - dot(away, rise);
        if ahead > margin {
            blocked += 1.0;
            gap += ahead / metre.z;
        }
    }
    if blocked == 0.0 {
        return textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy, at.z + margin);
    }
    let blur = clamp(gap / blocked * WIDE, 1.2 * texel, reach);
    var sum = 0.0;
    for (var i = 0; i < 20; i++) {
        let away = quad_disc(i, 20) * blur * metre.xy;
        let uv = at.xy + away;
        sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, vec2f(uv.x, clamp(uv.y, rows.x, rows.y)),
                                         at.z + dot(away, rise) + margin);
    }
    return sum / 20.0;
}

fn soft_shadow(normal: vec3f) -> f32 {
    let depth = -VERTEX.z;
    if depth >= frame.shadow_split.y || dot(normal, frame.fill) <= 0.0 {
        return 1.0;
    }
    // With one map the near one is never looked at.
    let single = frame.shadow_split.x <= 0.0;
    let half_texel = 0.5 / f32(textureDimensions(shadow_atlas).y);
    var shadow = 1.0;
    if single || depth > frame.shadow_split.x * 0.8 {
        shadow = soft_map(frame.shadow_far, vec2f(select(0.5, 0.0, single) + half_texel, 1.0 - half_texel), normal);
    }
    if depth < frame.shadow_split.x {
        let near = soft_map(frame.shadow_near, vec2f(half_texel, 0.5 - half_texel), normal);
        shadow = mix(near, shadow, smoothstep(frame.shadow_split.x * 0.8, frame.shadow_split.x, depth));
    }
    if SMOKE {
        shadow *= sun_through(VERTEX);
    }
    shadow = mix(shadow, 1.0, smoothstep(frame.shadow_fade.x, frame.shadow_fade.y, depth));
    return mix(1.0, shadow, frame.shadow_opacity);
}

// Straight up to 0.7, then slower and slower towards 1. In the range of the scene the curve of the lens does it.
fn shoulder(color: vec3f) -> vec3f {
    if SCENE_LIGHT {
        return color;
    }
    return soft_end(color);
}
// The same for light with the `HAZE` of `fog_at` in it. The sky and all that has no shoulder show that as it is, because
// it has its end already. So it must not get another one here, or land would be darker than the sky above it.
fn shoulder_in_air(color: vec3f) -> vec3f {
    if AIR == 0u || SCENE_LIGHT {
        return shoulder(color);
    }
    // `soft_end` the other way around.
    let over = clamp(HAZE - 0.7, vec3f(0.0), vec3f(0.2999));
    return soft_end(color + over / (1.0 - over / 0.3) - over);
}
// The brightest highlight of the sun. Much more than what a curve shows as white only makes hard edges.
fn most_shine() -> vec3f {
    return vec3f(select(4.0, 16.0, SCENE_LIGHT));
}

// What a material shines by itself, for `soft_lit`. Without this `lit` would add it too.
fn own_light() -> vec3f {
    let light = srgb_to_linear(EMISSION);
    EMISSION = vec3f(0.0);
    return light;
}

// All that `soft_lit()` finds out about this pixel.
fn soft_surface(glow: vec3f) -> SurfaceLight {
    // Light from the sky above, and less from the ground.
    let up = dot(normalize(NORMAL), frame.view[1].xyz);
    // Probes know what is above and below.
    if PROBES == 0u {
        AO *= 0.72 + 0.28 * up;
    }
    let front = select(-normalize(NORMAL), normalize(NORMAL), FRONT_FACING);
    let albedo = srgb_to_linear(sound_color(ALBEDO));
    // Metal only mirrors, and in an empty scene there is little to mirror. Keep its own colour visible.
    var out = lit_surface();
    // The air before it, which `lit_surface` has looked up, takes a part of all that is added from here on.
    var clear = 1.0;
    if AIR != 0u {
        clear -= COVERED;
    }
    var mirrored = vec3f(METALLIC * AO * (0.16 + 0.12 * up));
    if PROBES != 0u {
        mirrored = MIRRORED * (METALLIC * AO * 0.6 * (1.0 - mirrors_around() * frame.reflection));
    }
    var calm = surface_seen(out) + albedo * (mirrored * clear);
    if SKY_SIDES && PROBES == 0u {
        let to = mat3_from4(frame.inv_view) * normalize(NORMAL);
        let more = (frame.ambient_along * to).rgb * AO * (1.0 - METALLIC);
        out.diffuse += more;
        // The picture of a sky is enough to mirror.
        calm = max(calm + albedo * ((more - METALLIC * AO * (0.16 + 0.12 * up)) * clear), vec3f(0.0));
    }
    var s: Surface;
    s.normal = normalize(NORMAL);
    s.view = VIEW;
    s.roughness = max(ROUGHNESS, 0.06);
    s.f0 = mix(vec3f(0.16 * SPECULAR * SPECULAR), albedo, METALLIC);
    s.f90 = saturate(50.0 * s.f0.g);
    s.n_dot_v = max(dot(s.normal, s.view), 1e-4);
    var sun: Lit;
    let shadow = quad_mean(soft_shadow(front));
    if dot(front, frame.fill) > -0.05 {
        add_light(&sun, s, frame.fill, frame.fill_color * saturate(shadow), frame.fill_specular);
    }
    // What `calm` has too much of.
    var dark = vec3f(0.0);
    if OCCLUDED != 0u {
        dark = albedo * (mirrored * (1.0 - SEEN) * clear);
    }
    var direct = sun.diffuse * albedo * (1.0 - METALLIC) + min(sun.specular, most_shine());
    var own = glow;
    if FOG && frame.fog > 0.0 {
        if AIR == 0u {
            clear -= fog_at(VERTEX).a;
        }
        direct *= clear;
        own *= clear;
    }
    out.color = shoulder_in_air(calm + direct - dark) + own;
    out.sun = vec3f(0.0);
    out.diffuse += sun.diffuse;
    out.specular += min(sun.specular, most_shine());
    out.emission += glow;
    return out;
}
// `glow` is light of its own, which may be brighter than 1.
fn soft_lit(glow: vec3f) -> vec4f {
    return surface_exit(soft_surface(glow));
}
