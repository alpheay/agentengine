//! A small set of icons, drawn from lines on a field of 24 by 24, so that they are sharp at any size.
use agentengine_canvas::Canvas;
use agentengine_core::{Color, Rect2, Vec2};
use agentengine_reflect::Reflect;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Icon {
    Up,
    Down,
    Left,
    Right,
    Check,
    Close,
    Plus,
    Minus,
    Menu,
    Play,
    Pause,
    Search,
    Info,
    Warning,
    Settings,
    Sound,
    Heart,
    Star,
    Bolt,
    Shield,
    Sword,
    Potion,
    Key,
    Lock,
    Coin,
    Bag,
    Map,
    User,
    Trash,
    Save,
    Clock,
    Target,
    /// Back to how it was.
    Undo,
    /// And forward again.
    Redo,
}

enum Stroke {
    Line(&'static [[f32; 2]]),
    /// Centre and radius.
    Ring(f32, f32, f32),
    Fill(&'static [[f32; 2]]),
    Dot(f32, f32, f32),
}
use Stroke::{Dot, Fill, Line, Ring};

impl Icon {
    fn strokes(self) -> &'static [Stroke] {
        match self {
            Self::Up => &[Line(&[[6., 15.], [12., 9.], [18., 15.]])],
            Self::Down => &[Line(&[[6., 9.], [12., 15.], [18., 9.]])],
            Self::Left => &[Line(&[[15., 6.], [9., 12.], [15., 18.]])],
            Self::Right => &[Line(&[[9., 6.], [15., 12.], [9., 18.]])],
            Self::Check => &[Line(&[[5., 12.5], [10., 17.5], [19., 7.]])],
            Self::Close => &[Line(&[[6., 6.], [18., 18.]]), Line(&[[18., 6.], [6., 18.]])],
            Self::Plus => &[Line(&[[12., 5.], [12., 19.]]), Line(&[[5., 12.], [19., 12.]])],
            Self::Minus => &[Line(&[[5., 12.], [19., 12.]])],
            Self::Menu => {
                &[Line(&[[4., 6.], [20., 6.]]), Line(&[[4., 12.], [20., 12.]]), Line(&[[4., 18.], [20., 18.]])]
            }
            Self::Play => &[Fill(&[[7., 4.5], [19.5, 12.], [7., 19.5]])],
            Self::Pause => &[
                Fill(&[[6., 5.], [10., 5.], [10., 19.], [6., 19.]]),
                Fill(&[[14., 5.], [18., 5.], [18., 19.], [14., 19.]]),
            ],
            Self::Search => &[Ring(10.5, 10.5, 6.), Line(&[[15., 15.], [20., 20.]])],
            Self::Info => &[Ring(12., 12., 9.), Line(&[[12., 11.], [12., 16.5]]), Dot(12., 7.6, 1.3)],
            Self::Warning => &[
                Line(&[[12., 4.], [21., 19.5], [3., 19.5], [12., 4.]]),
                Line(&[[12., 10.], [12., 14.]]),
                Dot(12., 16.8, 1.2),
            ],
            Self::Settings => &[
                Line(&[[4., 7.], [12., 7.]]),
                Line(&[[18., 7.], [20., 7.]]),
                Ring(15., 7., 2.6),
                Line(&[[4., 17.], [6., 17.]]),
                Line(&[[12., 17.], [20., 17.]]),
                Ring(9., 17., 2.6),
            ],
            Self::Sound => &[
                Fill(&[[4., 9.5], [8., 9.5], [12.5, 5.], [12.5, 19.], [8., 14.5], [4., 14.5]]),
                Line(&[[15.5, 9.], [17., 12.], [15.5, 15.]]),
                Line(&[[18.5, 6.5], [21., 12.], [18.5, 17.5]]),
            ],
            Self::Heart => &[Fill(&[
                [12., 20.5],
                [4., 12.6],
                [3., 9.],
                [4.2, 5.8],
                [7., 4.4],
                [10., 5.2],
                [12., 7.8],
                [14., 5.2],
                [17., 4.4],
                [19.8, 5.8],
                [21., 9.],
                [20., 12.6],
            ])],
            Self::Star => &[Fill(&[
                [12., 3.],
                [14.7, 8.9],
                [21., 9.6],
                [16.3, 13.9],
                [17.6, 20.2],
                [12., 17.],
                [6.4, 20.2],
                [7.7, 13.9],
                [3., 9.6],
                [9.3, 8.9],
            ])],
            Self::Bolt => &[Fill(&[[13.5, 2.5], [5., 13.5], [11., 13.5], [10., 21.5], [19., 10.], [12.8, 10.]])],
            Self::Shield => &[Line(&[
                [12., 3.],
                [19.5, 6.],
                [19., 12.5],
                [16.4, 17.4],
                [12., 21.],
                [7.6, 17.4],
                [5., 12.5],
                [4.5, 6.],
                [12., 3.],
            ])],
            Self::Sword => &[
                Fill(&[[20.5, 3.5], [20., 8.], [10.2, 17.2], [6.8, 13.8], [16., 4.]]),
                Line(&[[4.8, 11.8], [12.2, 19.2]]),
                Line(&[[8., 16.], [4., 20.]]),
            ],
            Self::Potion => &[
                Line(&[[9., 3.5], [15., 3.5]]),
                Line(&[
                    [10., 3.5],
                    [10., 9.],
                    [5.8, 15.],
                    [6., 18.6],
                    [8.4, 20.5],
                    [15.6, 20.5],
                    [18., 18.6],
                    [18.2, 15.],
                    [14., 9.],
                    [14., 3.5],
                ]),
                Fill(&[[7.6, 14.5], [16.4, 14.5], [16.6, 17.8], [15., 19.], [9., 19.], [7.4, 17.8]]),
            ],
            Self::Key => &[
                Ring(8., 8.5, 4.3),
                Line(&[[11.2, 11.6], [19.5, 19.9]]),
                Line(&[[15.6, 16.], [18., 13.6]]),
                Line(&[[18.4, 18.8], [20.8, 16.4]]),
            ],
            Self::Lock => &[
                Fill(&[[5., 10.5], [19., 10.5], [19., 20.], [5., 20.]]),
                Line(&[[8., 10.], [8., 7.], [9.6, 4.6], [12., 3.8], [14.4, 4.6], [16., 7.], [16., 10.]]),
            ],
            Self::Coin => &[Ring(12., 12., 8.5), Line(&[[12., 7.5], [16., 12.], [12., 16.5], [8., 12.], [12., 7.5]])],
            Self::Bag => &[
                Line(&[[5., 8.5], [19., 8.5], [20., 20.], [4., 20.], [5., 8.5]]),
                Line(&[[8.5, 11.5], [8.5, 6.5], [10., 4.4], [12., 3.8], [14., 4.4], [15.5, 6.5], [15.5, 11.5]]),
            ],
            Self::Map => &[
                Line(&[
                    [3.5, 6.],
                    [9., 4.],
                    [15., 6.],
                    [20.5, 4.],
                    [20.5, 18.],
                    [15., 20.],
                    [9., 18.],
                    [3.5, 20.],
                    [3.5, 6.],
                ]),
                Line(&[[9., 4.], [9., 18.]]),
                Line(&[[15., 6.], [15., 20.]]),
            ],
            Self::User => &[
                Ring(12., 8., 4.),
                Line(&[[4.5, 20.5], [5.5, 17.], [8.5, 15.], [15.5, 15.], [18.5, 17.], [19.5, 20.5]]),
            ],
            Self::Trash => &[
                Line(&[[4., 6.5], [20., 6.5]]),
                Line(&[[9., 6.5], [9.5, 3.8], [14.5, 3.8], [15., 6.5]]),
                Line(&[[6., 6.5], [7., 20.5], [17., 20.5], [18., 6.5]]),
            ],
            Self::Save => &[
                Line(&[[4., 4.], [16.5, 4.], [20., 7.5], [20., 20.], [4., 20.], [4., 4.]]),
                Line(&[[8., 4.], [8., 9.], [15., 9.], [15., 4.]]),
                Line(&[[7.5, 20.], [7.5, 13.5], [16.5, 13.5], [16.5, 20.]]),
            ],
            Self::Clock => &[Ring(12., 12., 8.5), Line(&[[12., 7.], [12., 12.], [15.5, 14.]])],
            Self::Target => &[
                Ring(12., 12., 7.),
                Dot(12., 12., 1.8),
                Line(&[[12., 2.5], [12., 7.]]),
                Line(&[[12., 17.], [12., 21.5]]),
                Line(&[[2.5, 12.], [7., 12.]]),
                Line(&[[17., 12.], [21.5, 12.]]),
            ],
            Self::Undo => &[
                Line(&[[8.5, 13.5], [4., 9.], [8.5, 4.5]]),
                Line(&[[4., 9.], [14.5, 9.], [17.5, 9.9], [19.4, 12.], [20., 14.5], [20., 19.5]]),
            ],
            Self::Redo => &[
                Line(&[[15.5, 13.5], [20., 9.], [15.5, 4.5]]),
                Line(&[[20., 9.], [9.5, 9.], [6.5, 9.9], [4.6, 12.], [4., 14.5], [4., 19.5]]),
            ],
        }
    }

    /// Draw it into the largest square in the middle of `rect`.
    pub fn draw(self, canvas: &mut Canvas, rect: Rect2, color: Color) {
        let side = rect.size.x.min(rect.size.y);
        let scale = side / 24.;
        let start = rect.position + (rect.size - Vec2::splat(side)) * 0.5;
        let at = |p: &[f32; 2]| start + Vec2::new(p[0] * scale, p[1] * scale);
        let width = 2. * scale;
        for stroke in self.strokes() {
            match stroke {
                Line(points) => {
                    let mut line = [Vec2::ZERO; 16];
                    let count = points.len().min(16);
                    line.iter_mut().zip(*points).for_each(|(to, from)| *to = at(from));
                    canvas.draw_polyline(&line[..count], color, width, true);
                }
                Ring(x, y, radius) => canvas.draw_circle(at(&[*x, *y]), radius * scale, color, false, width, true),
                Dot(x, y, radius) => canvas.draw_circle(at(&[*x, *y]), radius * scale, color, true, -1., true),
                Fill(points) => {
                    let mut line = [Vec2::ZERO; 16];
                    let count = points.len().min(15);
                    line.iter_mut().zip(*points).for_each(|(to, from)| *to = at(from));
                    canvas.draw_colored_polygon(&line[..count], color, &[], None);
                    // Polygons have hard edges. A thin line around them is smooth.
                    line[count] = line[0];
                    canvas.draw_polyline(&line[..=count], color, scale * 0.8, true);
                }
            }
        }
    }
}
