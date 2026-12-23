# agentengine-core

The foundation of every crate: maths, fixed-step time (`time`), jobs (`jobs`) and errors a user can act on (`fault`).
The rest of this file is about `math`, which gives the same bits as Godot 4.6.3.

## Interface

- `Vec2 Vec3 Vec4`, `Vec2i Vec3i Vec4i`, `Color`, `Quat`, `Basis`, `Transform2D`, `Transform3D`, `Rect2`, `Rect2i`, `Aabb`, `Plane`.
- Components are `f32` fields. `v.x()` reads one as `f64`; `vec3(x, y, z)` builds from `f64`, `Vec3::new` from `f32`.
- Methods have their GDScript names. Where GDScript overloads or has optional arguments:
  `Transform2D::from_rotation` and `from_rotation_scale_skew`, `Quat::from_vectors`, `Basis::looking_at_front`,
  `get_euler_order`, `Plane::from_point` and `from_points`, `has_point_within`, `Rect2::intersects_or_touches`,
  `Color::rgb`, `with_alpha`, `named`. A method that may return null returns `Option`.
- `math::scalar`: GDScript's global functions, in `f64`. `math::scalar::single`: the same formulas in `f32`.
- `math::real`: the only source of `sin`, `atan2`, `exp`, `pow` and the like. Never call `f64::sin`: it differs between computers.

## Covered

What these types offer to GDScript, except OK-HSL and RGBE9995.

- Global: abs absf absi acos angle_difference asin atan atan2 ceil ceilf ceili clampf clampi cos deg_to_rad exp floorf floori
  fmod fposmod inverse_lerp is_equal_approx is_finite is_nan is_same is_zero_approx lerp_angle lerpf linear_to_db log maxf maxi
  minf mini move_toward nearest_po2 posmod pow rad_to_deg round roundf roundi signf signi sin smoothstep snappedf sqrt tan tanh wrapf wrapi.
  (`is_finite` and `is_nan` are methods of `f64`. `hash` and random numbers are not maths and live elsewhere.)
- Vectors: abs angle angle_to angle_to_point aspect bezier_interpolate bounce ceil clamp clampf clampi cross direction_to
  distance_squared_to distance_to dot floor from_angle is_equal_approx is_finite is_normalized is_zero_approx length length_squared lerp
  limit_length max max_axis_index min min_axis_index move_toward normalized orthogonal project rotated round sign signed_angle_to slerp
  slide snapped snappedf.
- Rotations and transforms: affine_inverse basis_xform determinant from_euler from_scale get_angle get_euler get_rotation_quaternion
  get_scale interpolate_with inverse looking_at orthonormalized rotated rotated_local scaled scaled_local slerp translated
  translated_local transposed.
- Bounds: encloses expand get_area get_center get_endpoint get_longest_axis_size get_shortest_axis_size get_support get_volume grow
  grow_individual has_area has_point has_surface has_volume intersection intersects intersects_ray intersects_segment merge.
- Color: blend darkened from_hsv from_string get_luminance html html_is_valid lerp lightened srgb_to_linear to_html to_rgba32.

## Precision rules

- Methods round their `f64` arguments to `f32` and compute in `f32`. Exceptions: `snapped` and the lengths of integer vectors work
  in `f64`, and so does one of the two sines in `Quat::slerp`.
- Global functions compute in `f64`, but `ease` and `step_decimals` first round their arguments to `f32`.
- `Quat / s` multiplies by `1 / s`; the other types divide.
- Conversion to an integer rounds toward zero and saturates; NaN becomes 0. Integer vectors wrap at 32 bits,
  also in the distances of `Vec2i`, but not in those of `Vec3i` and `Vec4i`.
- Surprises that are Godot's: `-color` is `1 - color`. `Vec2::normalized` keeps a vector whose squared length underflows, 3D returns zero.
- The reference is an editor build, which checks its input. A vector that should be normalized and is not gives a neutral result
  (zero, identity or the input), and so does a determinant of 0. Export templates skip these checks and compute on.

## Trigonometry, exp, log and pow

`real::portable` uses the `libm` crate: pure Rust, the same operations on every processor, so a Mac and a Windows PC agree.
**It does not equal Godot on a Mac bit for bit. No portable library measured here does.** Godot calls Apple's library there.

Share of inputs where a candidate differs from Apple, always in the last digits (`f64` by 1, except tan 3 and tanh 2):

| 20 million `f64` inputs | sin, cos | tan | atan2 | exp | log | pow | tanh |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `libm` 0.2.16 | 4-5 % | 41 % | 18 % | 10 % | 2 % | 10 % | 6-30 % |
| `pxfm` 0.2.2 | 4 % | 41 % | 1 % | 0.2 % | 0.01 % | 0.1 % | 0.4 % |

For `f32`, all 2^32 inputs were compared. Apple's combined sine and cosine, which rotations use, differs from `libm` for under 0.1 %
of the inputs below 1000. `atan2f` differs for 6 % of ordinary inputs.

- `real::platform` has the functions of this computer, always available and only for reading what
  Godot once computed on it. Inside `real::with_platform(|| ...)` all functions of `real` lead to it, on
  that thread only. It equals Godot on an arm64 Mac. On Windows that is unverified, as Godot may link another library there.
- A result of trigonometry can differ from Godot in its last digits. A test that compares such results must depend on this crate
  in `[dev-dependencies]` with the feature `system-math` and call `real::use_system_math()` first. On a Mac everything then
  equals Godot exactly. The feature must never reach a shipped program: its results would differ between computers.

## Memory

All types are `#[repr(C)]` with an alignment of 4 and no padding. The feature `bytemuck` makes them `Pod`.
Bytes: Vec2 8, Vec3 12, Vec4 16 (integers the same), Color, Quat, Plane, Rect2, Rect2i 16, Aabb and Transform2D 24, Basis 36,
Transform3D 48. `Basis` is stored by rows, `Transform2D` by columns.

## Tests

`cargo test -p agentengine-core`. `tests/math_data.rs` checks sizes and pins the portable functions, so running it on Windows proves that they agree there.
