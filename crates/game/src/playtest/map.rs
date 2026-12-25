//! Where the bots were and where they died, over a picture of the level.
use super::runner::Runner;
use crate::frame::fonts;
use crate::game::Game;
use crate::look::{Mood, Sky};
use crate::picture::{Pixels, Shot};
use crate::view::{Sight, fit};
use agentengine_canvas::{Align, Canvas, StyleBox, Tessellator, rasterize};
use agentengine_core::{Aabb, Color, Rect2, Result, Transform2D, Vec2, Vec3};

pub const SIZE: [u32; 2] = [1280, 800];

/// What is drawn over a level.
#[derive(Default)]
pub struct Marks {
    /// Where somebody was.
    pub been: Vec<Vec3>,
    pub deaths: Vec<Vec3>,
    pub won: Vec<Vec3>,
    /// Findings with their numbers.
    pub found: Vec<(Vec3, String)>,
    pub title: String,
}

const BEEN: u32 = 0x2f8fff;
const DEATH: u32 = 0xff3b30;
const WON: u32 = 0x35c759;
const FOUND: u32 = 0xffcc00;

fn color(hex: u32, alpha: f32) -> Color {
    Color::hex(hex << 8 | 0xff).with_alpha(f64::from(alpha))
}

/// The level as the runner has it now, from above or as a flat world, with the marks on it.
pub fn draw<G: Game>(runner: &mut Runner<G>, marks: &Marks, graphics: bool) -> Result<Pixels> {
    let all = marks.been.iter().chain(&marks.deaths).chain(&marks.won).chain(marks.found.iter().map(|(at, _)| at));
    let bounds = all.fold(None::<Aabb>, |all, at| {
        Some(all.map_or(Aabb { position: *at, size: Vec3::ZERO }, |all| all.expand(*at)))
    });
    let bounds = bounds.unwrap_or(Aabb { position: Vec3::ZERO, size: Vec3::ZERO });
    let bounds = bounds.grow(bounds.size.length() * 0.04 + 1.);
    let aspect = f64::from(SIZE[0]) / f64::from(SIZE[1]);
    let flat = runner.game().world().is_none_or(crate::plane::has_plane);
    let sight = if flat {
        let height = f64::from(bounds.size.y).max(f64::from(bounds.size.x) / aspect) as f32;
        let center = bounds.get_center();
        Sight::Flat { center: Vec2::new(center.x, center.y), height }
    } else {
        // Nearly from above, so that walls hide little and still look like walls.
        let eye = fit(bounds, Vec3::new(0., 1., 0.32), aspect);
        // By day and in clear air, or a map from so high shows only fog.
        if let Some(world) = runner.host.session.state.game.world_mut() {
            world.each::<&mut Sky>(|_, sky| *sky = Sky { fog: Some(0.), shadows: false, ..Sky::new(Mood::Day) });
        }
        Sight::Free { eye: eye.place.origin, target: bounds.get_center(), fov: 32. }
    };
    let mut shot = Shot { sight, ..Shot::new(SIZE) };
    // A flat game that draws everything itself can only be seen as it draws itself.
    if runner.host.compose(&shot).is_err() {
        shot.sight = Sight::Game;
    }
    let picture = runner.host.compose(&shot)?;
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    let (eye, plane, scale) =
        (picture.eye, picture.flat, crate::frame::scale(SIZE, runner.host.session.settings.canvas.into()));
    drop(picture);
    let place = |at: Vec3| match (&plane, &eye) {
        (Some(flat), _) => Some(flat.to_canvas(Vec2::new(at.x, at.y)) * scale),
        (_, Some(eye)) => eye.project(at, size),
        _ => None,
    };
    let taken = if graphics { runner.host.take(&shot).ok() } else { None };
    let mut canvas = Canvas::default();
    let whole = Rect2 { position: Vec2::ZERO, size };
    // Without a graphics card the marks alone still show the way.
    let mut pixels = taken.unwrap_or_else(|| {
        let ground = [24, 27, 33, 255].repeat((SIZE[0] * SIZE[1]) as usize);
        Pixels { width: SIZE[0], height: SIZE[1], rgba: ground }
    });
    if !brighten(&mut pixels.rgba) {
        canvas.draw_rect(whole, Color::BLACK.with_alpha(0.3), true, -1., false);
    }
    let mut dots = |all: &[Vec3], radius: f32, ink: Color, edge: Option<Color>| {
        for at in all.iter().filter_map(|at| place(*at)).filter(|at| whole.has_point(*at)) {
            if let Some(edge) = edge {
                canvas.draw_circle(at, radius + 1.5, edge, true, -1., true);
            }
            canvas.draw_circle(at, radius, ink, true, -1., true);
        }
    };
    // Many dots over each other become dense, and one alone is still seen.
    let count = marks.been.len().max(1) as f32;
    let much = (400. / count).clamp((1200. / count).min(0.12), 0.6);
    dots(&marks.been, 4., color(BEEN, much), None);
    // Deaths lie on top, since they say more than where the last coin was.
    let much = (60. / marks.won.len().max(1) as f32).clamp(0.1, 0.9);
    dots(&marks.won, 5., color(WON, much), Some(Color::WHITE.with_alpha(f64::from(much) * 0.6)));
    let much = (120. / marks.deaths.len().max(1) as f32).clamp(0.1, 0.9);
    let edge = (marks.deaths.len() < 300).then(|| Color::BLACK.with_alpha(f64::from(much) * 0.5));
    dots(&marks.deaths, if edge.is_some() { 6. } else { 5. }, color(DEATH, much), edge);
    let write = |canvas: &mut Canvas, text: &str, at: Vec2, size: u16, ink: Color| {
        canvas.draw_string(fonts::TEXT, at, text, Align::Left, -1., size, ink);
    };
    for (at, name) in &marks.found {
        let Some(at) = place(*at) else { continue };
        let at = at.clamp(Vec2::splat(16.), size - Vec2::splat(24.));
        canvas.draw_circle(at, 13., Color::BLACK, true, -1., true);
        canvas.draw_circle(at, 11., color(FOUND, 1.), true, -1., true);
        write(&mut canvas, name, at + Vec2::new(-4., 5.), 15, Color::BLACK);
    }
    // What the colors mean, on a strip of its own.
    let strip = Rect2 { position: Vec2::ZERO, size: Vec2::new(size.x, 34.) };
    canvas.draw_style_box(&StyleBox { fill: Color::BLACK.with_alpha(0.75), ..StyleBox::default() }, strip);
    write(&mut canvas, &marks.title, Vec2::new(14., 23.), 16, Color::WHITE);
    let mut x = size.x - 14.;
    let legend = [
        (!marks.found.is_empty(), "a finding", FOUND),
        (!marks.won.is_empty(), "won", WON),
        (!marks.deaths.is_empty(), "died", DEATH),
        (true, "was there", BEEN),
    ];
    for (shown, text, ink) in legend {
        if !shown {
            continue;
        }
        let fonts = runner.host.composer.fonts()?;
        x -= fonts.get_string_size(fonts::TEXT, text, Align::Left, -1., 15).map_or(60., |size| size.x);
        write(&mut canvas, text, Vec2::new(x, 23.), 15, Color::WHITE);
        canvas.draw_circle(Vec2::new(x - 12., 17.), 6., color(ink, 1.), true, -1., true);
        x -= 38.;
    }
    let fonts = runner.host.composer.fonts()?;
    let mut tessellator = Tessellator::default();
    let geometry = tessellator.tessellate(&canvas, Transform2D::IDENTITY, Some(fonts))?;
    let (width, height) = (pixels.width as usize, pixels.height as usize);
    rasterize(geometry, width, height, &mut pixels.rgba, &fonts.atlases, |_| None)?;
    Ok(pixels)
}

/// A map of a night or a cellar has to be read all the same. Says whether it was so dark.
fn brighten(rgba: &mut [u8]) -> bool {
    let mut count = [0_usize; 256];
    rgba.chunks_exact(4).for_each(|one| count[usize::from(one[0].max(one[1]).max(one[2]))] += 1);
    // What nearly everything is darker than. Single lamps say nothing about the rest.
    let (mut rest, mut light) = (rgba.len() / 4 / 20, 255);
    while light > 1 && count[light] <= rest {
        rest -= count[light];
        light -= 1;
    }
    if light > 90 {
        return false;
    }
    let much = (150. / light as f32).min(8.);
    let table: Vec<u8> = (0..256).map(|n| (255. * (n as f32 * much / 255.).min(1.).sqrt() * 0.72) as u8).collect();
    rgba.chunks_exact_mut(4).for_each(|one| one[..3].iter_mut().for_each(|n| *n = table[usize::from(*n)]));
    true
}
