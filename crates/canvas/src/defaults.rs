//! Rust has no optional positional parameters. This macro fills omitted
//! trailing parameters and emits a normal, statically checked method call.

#[doc(hidden)]
pub use agentengine_core::{Transform2D, Vec2};

/// Use CanvasItem defaults, e.g. `draw!(canvas, draw_line(a, b, color))`.
#[macro_export]
macro_rules! draw {
    (@call $canvas:expr, $method:ident, [$($arg:expr,)*], [$($default:expr,)*], []) => {
        ($canvas).$method($($arg,)* $($default,)*)
    };
    (@call $canvas:expr, $method:ident, [$($arg:expr,)*], [$head:expr,$($tail:expr,)*], [$next:expr,$($rest:expr,)*]) => {
        $crate::draw!(@call $canvas, $method, [$($arg,)* $next,], [$($tail,)*], [$($rest,)*])
    };
    ($p:expr, draw_rect($r:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_rect,[$r,$c,],[true,-1.,false,],[$($x,)*])
    };
    ($p:expr, draw_circle($o:expr,$r:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_circle,[$o,$r,$c,],[true,-1.,false,],[$($x,)*])
    };
    ($p:expr, draw_line($a:expr,$b:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_line,[$a,$b,$c,],[-1.,false,],[$($x,)*])
    };
    ($p:expr, draw_dashed_line($a:expr,$b:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_dashed_line,[$a,$b,$c,],[-1.,2.,true,false,],[$($x,)*])
    };
    ($p:expr, draw_arc($o:expr,$r:expr,$a:expr,$b:expr,$n:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_arc,[$o,$r,$a,$b,$n,$c,],[-1.,false,],[$($x,)*])
    };
    ($p:expr, draw_polygon($v:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_polygon,[$v,$c,],[&[],None,],[$($x,)*])
    };
    ($p:expr, draw_colored_polygon($v:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_colored_polygon,[$v,$c,],[&[],None,],[$($x,)*])
    };
    ($p:expr, draw_primitive($v:expr,$c:expr,$uv:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_primitive,[$v,$c,$uv,],[None,],[$($x,)*])
    };
    ($p:expr, draw_mesh($mesh:expr,$tex:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_mesh,[$mesh,$tex,],[$crate::defaults::Transform2D::IDENTITY,$crate::WHITE,],[$($x,)*])
    };
    ($p:expr, draw_texture($t:expr,$v:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_texture,[$t,$v,],[$crate::WHITE,],[$($x,)*])
    };
    ($p:expr, draw_texture_rect($t:expr,$r:expr,$tile:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_texture_rect,[$t,$r,$tile,],[$crate::WHITE,false,],[$($x,)*])
    };
    ($p:expr, draw_texture_rect_region($t:expr,$r:expr,$src:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_texture_rect_region,[$t,$r,$src,],[$crate::WHITE,false,true,],[$($x,)*])
    };
    ($p:expr, draw_string($f:expr,$v:expr,$s:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_string,[$f,$v,$s,],[$crate::Align::Left,-1.,$crate::DEFAULT_FONT_SIZE,$crate::WHITE,],[$($x,)*])
    };
    ($p:expr, draw_string_outline($f:expr,$v:expr,$s:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_string_outline,[$f,$v,$s,],[$crate::Align::Left,-1.,$crate::DEFAULT_FONT_SIZE,1,$crate::WHITE,],[$($x,)*])
    };
    ($p:expr, draw_multiline_string($f:expr,$v:expr,$s:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_multiline_string,[$f,$v,$s,],[$crate::Align::Left,-1.,$crate::DEFAULT_FONT_SIZE,-1,$crate::WHITE,],[$($x,)*])
    };
    ($p:expr, draw_char($f:expr,$v:expr,$ch:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_char,[$f,$v,$ch,],[$crate::DEFAULT_FONT_SIZE,$crate::WHITE,],[$($x,)*])
    };
    ($p:expr, draw_set_transform($v:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,draw_set_transform,[$v,],[0.,$crate::defaults::Vec2::ONE,],[$($x,)*])
    };
    ($p:expr, draw_set_transform_matrix($t:expr)) => { ($p).draw_set_transform_matrix($t) };
    ($p:expr, draw_style_box($s:expr,$r:expr)) => { ($p).draw_style_box($s,$r) };
    // All four polyline / multiline variants share the same optional tail.
    ($p:expr, $method:ident($points:expr,$c:expr $(,$x:expr)* $(,)?)) => {
        $crate::draw!(@call $p,$method,[$points,$c,],[-1.,false,],[$($x,)*])
    };
}
