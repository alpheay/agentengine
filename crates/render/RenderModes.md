# Godot render modes

The directive for each `render_mode` of a Godot spatial shader. Select the pass from the
shader type and the use of alpha. Lighting, fog, shadow reception and custom transforms are
written in the shader; `lighting`, `fog`, `shadows`, `diffuse`, `specular` and `vertex` only
state what it does.

| Godot | Directive |
|---|---|
| blend_mix, blend_add, blend_disabled | `blend=mix`, `blend=add`, `blend=none` |
| cull_back, cull_front, cull_disabled | `cull=back`, `cull=front`, `cull=none` |
| depth_draw_always | `depth=write` |
| depth_draw_never | `depth=read` |
| depth_test_disabled, with any depth_draw | `depth=none` |
| depth_prepass_alpha | `depth=prepass`, which the renderer does not draw yet |
| unshaded | `lighting=unshaded` |
| fog_disabled | `fog=off` |
| shadows_disabled | `shadows=off` |
| skip_vertex_transform | `vertex=skip` |
| diffuse_burley, diffuse_lambert, diffuse_lambert_wrap | `diffuse=burley`, `diffuse=lambert`, `diffuse=lambert_wrap` |
| specular_schlick_ggx, specular_disabled | `specular=schlick_ggx`, `specular=off` |
