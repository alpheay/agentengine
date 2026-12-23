//! What the maths types are in memory, and that the portable functions are the
//! same on every computer.
use agentengine_core::math::real::{self, portable};
use agentengine_core::*;

/// Plain data without padding, so a slice of them can go to the GPU or a file as bytes.
#[test]
fn types_are_plain_data_of_a_known_size() {
    fn check<T: bytemuck::Pod>(size: usize) {
        assert_eq!(size_of::<T>(), size, "size of {}", std::any::type_name::<T>());
        assert_eq!(align_of::<T>(), 4, "alignment of {}", std::any::type_name::<T>());
    }
    check::<Vec2>(8);
    check::<Vec3>(12);
    check::<Vec4>(16);
    check::<Vec2i>(8);
    check::<Vec3i>(12);
    check::<Vec4i>(16);
    check::<Color>(16);
    check::<Quat>(16);
    check::<Plane>(16);
    check::<Rect2>(16);
    check::<Rect2i>(16);
    check::<Aabb>(24);
    check::<Transform2D>(24);
    check::<Basis>(36);
    check::<Transform3D>(48);
}

/// The layout that shaders and saved files rely on: a basis is stored by rows.
#[test]
fn fields_are_in_the_documented_order() {
    let t = Transform3D::from_columns(
        vec3(1.0, 4.0, 7.0),
        vec3(2.0, 5.0, 8.0),
        vec3(3.0, 6.0, 9.0),
        vec3(10.0, 11.0, 12.0),
    );
    let expected: [f32; 12] = std::array::from_fn(|i| i as f32 + 1.0);
    assert_eq!(bytemuck::cast::<_, [f32; 12]>(t), expected);
    let flat = Transform2D::new(vec2(1.0, 2.0), vec2(3.0, 4.0), vec2(5.0, 6.0));
    assert_eq!(bytemuck::cast::<_, [f32; 6]>(flat), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

/// Inputs for one function: from -8 to 8, and across all magnitudes.
fn inputs() -> impl Iterator<Item = (f64, f64)> {
    let mut state = 0u64;
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z ^ (z >> 27)
    };
    (0..200_000).map(move |i| {
        let mut value = || {
            let near = (next() >> 11) as f64 / (1u64 << 49) as f64 - 8.0;
            if i % 4 == 0 { near * 2f64.powi((next() % 120) as i32 - 60) } else { near }
        };
        (value(), value())
    })
}

/// One number for all bits a function returns. All NaN count as the same value.
fn digest(f: impl Fn(f64, f64) -> f64) -> u64 {
    inputs().fold(0xcbf2_9ce4_8422_2325, |hash, (x, y)| {
        let v = f(x, y);
        let bits = if v.is_nan() { u64::MAX } else { v.to_bits() };
        (hash ^ bits).wrapping_mul(0x100_0000_01b3).rotate_left(23)
    })
}

/// The digests were taken on an arm64 Mac. A Windows PC must get the same ones,
/// or it would generate other worlds.
#[test]
fn portable_functions_give_the_same_bits_on_every_computer() {
    type Function = fn(f64, f64) -> f64;
    let functions: [(&str, Function, u64); 20] = [
        ("sin", |x, _| portable::sin(x), 0x24c4_0d8f_7dba_ade1),
        ("cos", |x, _| portable::cos(x), 0xb19c_0114_653a_b81e),
        ("tan", |x, _| portable::tan(x), 0xed0d_e6aa_4a39_0233),
        ("asin", |x, _| portable::asin(x / 8.0), 0x0d9c_f762_3360_a5d3),
        ("acos", |x, _| portable::acos(x / 8.0), 0x8f68_8bef_5f49_7562),
        ("atan", |x, _| portable::atan(x), 0x4d68_26e5_6834_c808),
        ("atan2", portable::atan2, 0x6e9c_aafd_7c1f_c0bc),
        ("exp", |x, _| portable::exp(x), 0xc92e_400e_433e_b157),
        ("log", |x, _| portable::log(x), 0xad0b_1359_06cc_2103),
        ("pow", |x, y| portable::pow(x.abs(), y), 0xdb3a_f4f3_8e7e_3aa4),
        ("tanh", |x, _| portable::tanh(x), 0xe021_5241_180e_000e),
        ("fmod", portable::fmod, 0x765e_775f_302f_8726),
        ("sinf", |x, _| portable::sinf(x as f32) as f64, 0x2966_622f_7414_5868),
        ("cosf", |x, _| portable::cosf(x as f32) as f64, 0xfd01_861f_81de_dee4),
        ("asinf", |x, _| portable::asinf(x as f32 / 8.0) as f64, 0x56e3_e229_f53b_86c0),
        ("acosf", |x, _| portable::acosf(x as f32 / 8.0) as f64, 0x9ed0_58cf_c6bd_baed),
        ("atan2f", |x, y| portable::atan2f(x as f32, y as f32) as f64, 0x0af1_0b3d_ee10_8572),
        ("expf", |x, _| portable::expf(x as f32) as f64, 0x9b7c_4b2e_0ea6_1608),
        ("logf", |x, _| portable::logf(x as f32) as f64, 0x62a2_b396_7bdf_0a1f),
        ("powf", |x, y| portable::powf(x.abs() as f32, y as f32) as f64, 0xc7dc_5ccf_3990_80f7),
    ];
    let wrong: Vec<String> = functions
        .iter()
        .map(|(name, f, expected)| (name, digest(f), expected))
        .filter(|(_, got, expected)| got != *expected)
        .map(|(name, got, _)| format!("{name} {got:#018x}"))
        .collect();
    assert!(wrong.is_empty(), "other results than on a Mac:\n{}", wrong.join("\n"));
}

#[test]
fn both_functions_at_once_equal_each_alone() {
    for (x, _) in inputs() {
        let x = x as f32;
        assert_eq!(portable::sincosf(x), (portable::sinf(x), portable::cosf(x)), "at {x}");
    }
}

/// A guard for the measurements in the README: a distance of 3 in the last digit at most.
#[test]
#[cfg(target_os = "macos")]
fn portable_functions_stay_close_to_the_reference() {
    use agentengine_core::math::real::platform;
    type Pair = (&'static str, fn(f64, f64) -> f64, fn(f64, f64) -> f64);
    let pairs: [Pair; 11] = [
        ("sin", |x, _| portable::sin(x), |x, _| platform::sin(x)),
        ("cos", |x, _| portable::cos(x), |x, _| platform::cos(x)),
        ("tan", |x, _| portable::tan(x), |x, _| platform::tan(x)),
        ("asin", |x, _| portable::asin(x / 8.0), |x, _| platform::asin(x / 8.0)),
        ("acos", |x, _| portable::acos(x / 8.0), |x, _| platform::acos(x / 8.0)),
        ("atan", |x, _| portable::atan(x), |x, _| platform::atan(x)),
        ("atan2", portable::atan2, platform::atan2),
        ("exp", |x, _| portable::exp(x), |x, _| platform::exp(x)),
        ("log", |x, _| portable::log(x), |x, _| platform::log(x)),
        ("pow", |x, y| portable::pow(x.abs(), y), |x, y| platform::pow(x.abs(), y)),
        ("tanh", |x, _| portable::tanh(x), |x, _| platform::tanh(x)),
    ];
    for (name, ours, reference) in pairs {
        for (x, y) in inputs() {
            let (a, b) = (ours(x, y), reference(x, y));
            let same = a == b || a.is_nan() && b.is_nan();
            assert!(same || a.to_bits().abs_diff(b.to_bits()) <= 3, "{name}({x}, {y}): {a} and {b}");
        }
    }
}

/// The game's own functions do not follow `platform`, which this file also calls.
#[test]
fn the_default_functions_are_the_portable_ones() {
    for (x, y) in inputs() {
        let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
        assert!(same(real::sin(x), portable::sin(x)), "sin({x})");
        assert!(same(real::tan(x), portable::tan(x)), "tan({x})");
        assert!(same(real::atan2(x, y), portable::atan2(x, y)), "atan2({x}, {y})");
        assert!(same(real::pow(x.abs(), y), portable::pow(x.abs(), y)), "pow({x}, {y})");
        assert_eq!(real::sincosf(x as f32), portable::sincosf(x as f32), "sincosf({x})");
    }
}

/// Godot subtracts in 32 bits for two components, and in 64 bits for more.
#[test]
fn far_integer_distances_wrap_in_2d_only() {
    let far = vec2i(2147483647, 0);
    assert_eq!(far.distance_to(-far), 2.0);
    assert_eq!(far.distance_squared_to(-far), 4);
    let far = vec3i(2147483647, 0, 0);
    assert_eq!(far.distance_to(-far), 4294967294.0);
}
