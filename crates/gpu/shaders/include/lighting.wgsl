// The light on a material with ALBEDO, ROUGHNESS, METALLIC and so on. The
// shader's DIFFUSE, SPECULAR_LIGHT, SHADOWS and FOG constants pick the variant.
const DIFFUSE_BURLEY = 0;
const DIFFUSE_WRAP = 1;
// Of a Godot shader whose render_mode names none.
const DIFFUSE_LAMBERT = 2;

// Without it, only the sun and the fill light reach the object. Then a pixel reads
// nothing about its object, which is worth a pipeline of its own.
override EVERY_LIGHT: bool = true;

struct Surface {
    normal: vec3f,
    view: vec3f,
    n_dot_v: f32,
    f0: vec3f,
    f90: f32,
    roughness: f32,
}
struct Lit {
    diffuse: vec3f,
    specular: vec3f,
}

fn fifth(u: f32) -> f32 {
    let m = 1.0 - u;
    let m2 = m * m;
    return m2 * m2 * m;
}

fn add_light(lit: ptr<function, Lit>, s: Surface, to_light: vec3f, color: vec3f, specular: f32) {
    let n_dot_l = min(dot(s.normal, to_light), 1.0);
    let lit_side = max(n_dot_l, 0.0);
    let half_way = normalize(s.view + to_light);
    let l_dot_h = saturate(dot(to_light, half_way));
    var diffuse: f32;
    if DIFFUSE == DIFFUSE_WRAP {
        diffuse = max(0.0, (n_dot_l + s.roughness) / ((1.0 + s.roughness) * (1.0 + s.roughness))) * (1.0 / PI);
    } else if DIFFUSE == DIFFUSE_LAMBERT {
        diffuse = lit_side * (1.0 / PI);
    } else {
        let edge = 2.0 * l_dot_h * l_dot_h * s.roughness - 0.5;
        diffuse = (1.0 / PI) * (1.0 + edge * fifth(s.n_dot_v)) * (1.0 + edge * fifth(lit_side)) * lit_side;
    }
    (*lit).diffuse += color * diffuse + color * (1.0 / PI - diffuse) * BACKLIGHT;
    if SPECULAR_LIGHT && s.roughness > 0.0 {
        let n_dot_h = saturate(dot(s.normal, half_way));
        let alpha = s.roughness * s.roughness;
        let a = n_dot_h * alpha;
        let k = alpha / (1.0 - n_dot_h * n_dot_h + a * a);
        let spread = k * k * (1.0 / PI);
        let hidden = 0.5 / mix(2.0 * lit_side * s.n_dot_v, lit_side + s.n_dot_v, alpha);
        let fresnel = s.f0 + (s.f90 - s.f0) * fifth(l_dot_h);
        (*lit).specular += lit_side * spread * fresnel * hidden * color * specular;
    }
}

fn shadow_tap(at: vec3f) -> f32 {
    let p = frame.shadow_pixel;
    var sum = textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy, at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy + vec2f(p, 0.0), at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy - vec2f(p, 0.0), at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy + vec2f(0.0, p), at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy - vec2f(0.0, p), at.z);
    return sum * 0.2;
}

// Two shadow maps: a sharp one near the camera that blends into a wide one.
fn sun_shadow(normal: vec3f) -> f32 {
    let depth = -VERTEX.z;
    if depth >= frame.shadow_split.y {
        return 1.0;
    }
    let lift = normal * (1.0 - max(0.0, dot(frame.sun, -normal)));
    let far = (frame.shadow_far * vec4f(VERTEX + lift * frame.shadow_normal_bias.y, 1.0)).xyz;
    var shadow = shadow_tap(far);
    if depth < frame.shadow_split.x {
        let near = (frame.shadow_near * vec4f(VERTEX + lift * frame.shadow_normal_bias.x, 1.0)).xyz;
        shadow = mix(shadow_tap(near), shadow, smoothstep(0.0, frame.shadow_split.x, depth));
    }
    shadow = mix(shadow, 1.0, smoothstep(frame.shadow_fade.x, frame.shadow_fade.y, depth));
    return mix(1.0, shadow, frame.shadow_opacity);
}

// The cell of the grid that this pixel lies in: where its lamps start and end in `lamp_cells`,
// counted in half words.
fn lamp_cell() -> vec2u {
    let depth = -VERTEX.z;
    if depth > frame.lamp_depth.z {
        return vec2u(0u);
    }
    let grid = frame.lamp_grid.xyz;
    let w = frame.clip[2].w * VERTEX.z + frame.clip[3].w;
    let picture = vec2f(frame.clip[0].x * VERTEX.x, -frame.clip[1].y * VERTEX.y) / w * 0.5 + 0.5;
    let slice = log2(max(depth, 1e-6)) * frame.lamp_depth.x + frame.lamp_depth.y;
    let cell = vec3u(clamp(vec3f(picture * vec2f(grid.xy), slice), vec3f(0.0), vec3f(grid) - 1.0));
    let index = (cell.z * grid.y + cell.y) * grid.x + cell.x;
    return vec2u(lamp_cells[index], lamp_cells[index + 1u]);
}

// Which face of a cube a direction points to, and the direction as this face sees it: right, up
// and the distance along its axis. `turn` in maps.rs of the renderer does the same.
fn lamp_side(v: vec3f) -> u32 {
    let size = abs(v);
    if size.z >= size.x && size.z >= size.y {
        return select(1u, 0u, v.z < 0.0);
    }
    if size.x >= size.y {
        return select(3u, 2u, v.x < 0.0);
    }
    return select(5u, 4u, v.y < 0.0);
}
fn lamp_face(face: u32, v: vec3f) -> vec3f {
    switch face {
        case 0u: { return vec3f(v.x, v.y, -v.z); }
        case 1u: { return vec3f(-v.x, v.y, v.z); }
        case 2u: { return vec3f(-v.z, v.y, -v.x); }
        case 3u: { return vec3f(v.z, v.y, v.x); }
        case 4u: { return vec3f(v.x, -v.z, -v.y); }
        default: { return vec3f(v.x, v.z, v.y); }
    }
}

// What the filter of a shadow needs for each of its texels.
struct LampFilter {
    // The corner between the four texels around the pixel, in the atlas.
    corner: vec2f,
    // From there to the pixel.
    part: vec2f,
    // Depth of the surface at the pixel, and how it changes from texel to texel.
    depth: f32,
    slope: vec2f,
}
// The light through four texels. The surface goes on as a plane, so each texel is compared with
// the depth that the surface has there. Nothing behind the pixel itself hides it.
fn lamp_texels(f: LampFilter, step: vec2f, across: vec2f, down: vec2f) -> f32 {
    let found = textureGather(spot_depth, nearest_clamp, (f.corner + step) * frame.lamp_depth.w);
    let x = vec4f(-0.5, 0.5, 0.5, -0.5) + step.x - f.part.x;
    let y = vec4f(0.5, 0.5, -0.5, -0.5) + step.y - f.part.y;
    let own = f.depth + max(f.slope.x * x + f.slope.y * y, vec4f(0.0));
    // The light goes out over one step of the 16 bits. With a `select` in this place Metal rounds
    // the loop over the lamps of an object differently, and old pictures change by a bit.
    return dot(saturate((own - found) * 65535.0 + 1.0), across.xyyx * down.yyxx);
}
fn lamp_weights(distance: vec2f, radius: f32) -> vec2f {
    let near = max(1.0 - distance * distance / (radius * radius), vec2f(0.0));
    return near * near;
}

// How much of the light of a lamp arrives here, from its map in the atlas. `flat_normal` is that
// of the triangle, pointing to either side.
fn lamp_shadow(index: u32, flat_normal: vec3f) -> f32 {
    let map = lamp_maps[index];
    if map.faces == 0u {
        return 1.0;
    }
    let point = vec4f(VERTEX, 1.0);
    var at = vec3f(dot(map.to_lamp[0], point), dot(map.to_lamp[1], point), dot(map.to_lamp[2], point));
    var normal = vec3f(
        dot(map.to_lamp[0].xyz, flat_normal), dot(map.to_lamp[1].xyz, flat_normal), dot(map.to_lamp[2].xyz, flat_normal));
    let face = select(0u, lamp_side(at), map.faces == 6u);
    at = lamp_face(face, at);
    normal = lamp_face(face, normal);
    let picture = at.xy / at.z * map.spread * vec2f(0.5, -0.5) + 0.5;
    if at.z <= 0.0 || any(picture != saturate(picture)) {
        return 1.0;
    }
    // Lift the surface towards the lamp by a part of a texel and of a pixel. The two pictures may
    // show versions of a mesh that differ by as much.
    let texel = 2.0 / (map.size * map.spread);
    let pixel = 2.0 * frame.pixel.y * abs((frame.clip[2].w * VERTEX.z + frame.clip[3].w) / frame.clip[1].y);
    let height = dot(normal, at);
    let lifted = max(abs(height) - map.bias * (0.5 * texel * at.z + pixel), 1e-4 * at.z);
    // On a plane one over the distance along the axis changes evenly over the map.
    let plane = normal * (sign(height) * map.depth.y / lifted);

    let place = clamp(picture * map.size, vec2f(map.radius + 0.5), vec2f(map.size - map.radius - 0.5));
    let corner = round(place);
    let tiles = map.tiles[face >> 1u] >> (16u * (face & 1u));
    var f: LampFilter;
    f.corner = corner + 64.0 * vec2f(vec2u(tiles, tiles >> 8u) & vec2u(255u));
    f.part = place - corner;
    // The depth has 16 bits.
    f.depth = map.depth.x + abs(height) * map.depth.y / (lifted * at.z) + map.bias * 2.0 / 65535.0;
    f.slope = plane.xy * vec2f(texel, -texel);

    let x0 = lamp_weights(vec2f(-2.5, -1.5) - f.part.x, map.radius);
    let x1 = lamp_weights(vec2f(-0.5, 0.5) - f.part.x, map.radius);
    let x2 = lamp_weights(vec2f(1.5, 2.5) - f.part.x, map.radius);
    let y0 = lamp_weights(vec2f(-2.5, -1.5) - f.part.y, map.radius);
    let y1 = lamp_weights(vec2f(-0.5, 0.5) - f.part.y, map.radius);
    let y2 = lamp_weights(vec2f(1.5, 2.5) - f.part.y, map.radius);
    var light = lamp_texels(f, vec2f(-2.0, -2.0), x0, y0);
    light += lamp_texels(f, vec2f(0.0, -2.0), x1, y0);
    light += lamp_texels(f, vec2f(2.0, -2.0), x2, y0);
    light += lamp_texels(f, vec2f(-2.0, 0.0), x0, y1);
    light += lamp_texels(f, vec2f(0.0, 0.0), x1, y1);
    light += lamp_texels(f, vec2f(2.0, 0.0), x2, y1);
    light += lamp_texels(f, vec2f(-2.0, 2.0), x0, y2);
    light += lamp_texels(f, vec2f(0.0, 2.0), x1, y2);
    light += lamp_texels(f, vec2f(2.0, 2.0), x2, y2);
    let all = dot(x0 + x1 + x2, vec2f(1.0)) * dot(y0 + y1 + y2, vec2f(1.0));
    return mix(1.0, light / all, map.opacity);
}

// The lamps in the cell of this pixel. `lit` has a loop like this for the few lamps of an object.
// That one stays as it is, so that a picture without the grid keeps every bit.
fn add_lamps(lit: ptr<function, Lit>, s: Surface, front_normal: vec3f) {
    let layers = draws[DRAW].layers;
    let sides = cross(dpdx(VERTEX), dpdy(VERTEX));
    let size = length(sides);
    let flat_normal = select(front_normal, sides / size, size > 0.0);
    // A side that gets no light needs no shadow.
    let see_through = DIFFUSE == DIFFUSE_WRAP || any(BACKLIGHT != vec3f(0.0));
    let cell = lamp_cell();
    for (var i = cell.x; i < cell.y; i++) {
        let index = (lamp_cells[i >> 1u] >> (16u * (i & 1u))) & 0xffffu;
        let light = lights[index];
        let ray = light.position - VERTEX;
        let distance = length(ray);
        var near = distance * light.inv_radius;
        near *= near;
        near = max(1.0 - near * near, 0.0);
        if near <= 0.0 || (light.layers & layers) == 0u {
            continue;
        }
        let to_light = ray / distance;
        var strength = near * near * pow(max(distance, 0.0001), -light.attenuation);
        if light.cone > -1.5 {
            let inside = max(dot(-to_light, light.direction), light.cone);
            let rim = max(0.0001, (1.0 - inside) / (1.0 - light.cone));
            strength *= 1.0 - pow(rim, light.cone_attenuation);
        }
        if SHADOWS && strength > 0.0 && (see_through || dot(s.normal, to_light) > 0.0) {
            if light.casts_shadow > 0.0 {
                let at = frame.spot_clip * vec4f(VERTEX + front_normal * (0.001 * distance), 1.0);
                let uv = at.xy / at.w * vec2f(0.5, -0.5) + 0.5;
                strength *= textureSampleCompareLevel(spot_depth, shadow_compare, uv, at.z / at.w + 0.00005);
            } else {
                strength *= lamp_shadow(index, flat_normal);
            }
        }
        add_light(lit, s, to_light, light.color * strength, light.specular);
    }
}

fn lit() -> vec4f {
    let geometry_normal = normalize(NORMAL);
    // A shadow is looked up away from the front, also where the back is seen and lit.
    let front_normal = select(-geometry_normal, geometry_normal, FRONT_FACING);
    let albedo = srgb_to_linear(max(ALBEDO, vec3f(0.0)));
    let emission = srgb_to_linear(EMISSION);
    var s: Surface;
    s.normal = geometry_normal;
    s.view = VIEW;
    s.roughness = ROUGHNESS;
    s.f0 = mix(vec3f(0.16 * SPECULAR * SPECULAR), albedo, METALLIC);
    s.f90 = saturate(50.0 * s.f0.g);
    let facing = dot(s.normal, s.view);
    s.n_dot_v = max(facing, 1e-4);

    var base: Lit;
    if frame.reflection > 0.0 {
        let mirrored = mix(reflect(-s.view, s.normal), s.normal, s.roughness * s.roughness);
        let horizon = min(1.0 + dot(mirrored, s.normal), 1.0);
        let direction = mat3_from4(frame.inv_view) * mirrored;
        // The curve is meant for a cube with six levels. A small one
        // has four, so everything rougher than 0.36 reflects the last of them.
        let level = min(sqrt(s.roughness) * 5.0, f32(textureNumLevels(radiance) - 1u));
        let sky = textureSampleLevel(radiance, linear_mipmap_clamp, direction, level).rgb;
        base.specular = srgb_to_linear(sky) * horizon * horizon * frame.reflection;
    }
    var ambient = frame.ambient * AO;
    // Dark ambient light hides reflections, except on polished metal.
    let open = min(dot(ambient, vec3f(0.3, 0.59, 0.11)) * 2.0 * 4.0, 1.0);
    base.specular *= max(min((1.0 - s.roughness) * METALLIC * open * 10.0, 1.0), open);
    ambient *= albedo;

    // An approximation of how much of the surroundings the surface reflects.
    let r = s.roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * saturate(facing))) * r.x + r.y;
    let env = vec2f(-1.04, 1.04) * a004 + r.zw;
    base.specular *= env.x * s.f0 + env.y * clamp(50.0 * s.f0.g, METALLIC, 1.0);

    var left = 0u;
    var mode = 0u;
    if EVERY_LIGHT {
        left = draws[DRAW].lights;
        mode = draws[DRAW].mode;
    }
    let fill = select(frame.fill_color, vec3f(0.0), (mode & 4u) != 0u);
    add_light(&base, s, frame.fill, fill, frame.fill_specular);
    if EVERY_LIGHT && frame.lamp_grid.w != 0u {
        add_lamps(&base, s, front_normal);
        left = 0u;
    }
    while EVERY_LIGHT && left != 0u {
        let light = lights[firstTrailingBit(left)];
        left &= left - 1u;
        let ray = light.position - VERTEX;
        let distance = length(ray);
        var near = distance * light.inv_radius;
        near *= near;
        near = max(1.0 - near * near, 0.0);
        if near <= 0.0 {
            continue;
        }
        let to_light = ray / distance;
        var strength = near * near * pow(max(distance, 0.0001), -light.attenuation);
        if light.cone > -1.5 {
            let inside = max(dot(-to_light, light.direction), light.cone);
            let rim = max(0.0001, (1.0 - inside) / (1.0 - light.cone));
            strength *= 1.0 - pow(rim, light.cone_attenuation);
            if SHADOWS && light.casts_shadow > 0.0 && strength > 0.0 {
                let at = frame.spot_clip * vec4f(VERTEX + front_normal * (0.001 * distance), 1.0);
                let uv = at.xy / at.w * vec2f(0.5, -0.5) + 0.5;
                strength *= textureSampleCompareLevel(spot_depth, shadow_compare, uv, at.z / at.w + 0.00005);
            }
        }
        add_light(&base, s, to_light, light.color * strength, light.specular);
    }

    var sun: Lit;
    let shadow = select(1.0, sun_shadow(front_normal), SHADOWS);
    let direct = select(frame.sun_color, vec3f(0.0), (mode & 2u) != 0u);
    add_light(&sun, s, frame.sun, direct * shadow, frame.sun_specular);
    // Without shadows the sun is light like any other.
    if frame.shadow_split.y <= 0.0 {
        base.diffuse += sun.diffuse;
        base.specular += sun.specular;
        sun = Lit();
    }

    let body = albedo * (1.0 - METALLIC);
    var color = base.diffuse * body + base.specular + emission + ambient * (1.0 - METALLIC);
    var sunlight = sun.diffuse * body + sun.specular;
    if FOG && frame.fog > 0.0 {
        let fog = fog_at(VERTEX);
        color = mix(color, fog.rgb, fog.a);
        sunlight *= 1.0 - fog.a;
    }
    // Like Godot's compatibility renderer, add a sun with shadows after encoding to sRGB.
    return vec4f(linear_to_srgb(color) + linear_to_srgb(sunlight), ALPHA);
}
