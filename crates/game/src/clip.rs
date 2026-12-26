//! Every tick of a film as a picture for a video. The game only draws: the tool that has asked makes the file, so that
//! no game is built with an encoder.
use crate::closeup::{Bounds, part};
use crate::film::Strip;
use crate::game::Game;
use crate::host::Host;
use crate::picture::Shot;
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Value, json};
use std::collections::VecDeque;
use std::io::Write;
use std::net::{Ipv4Addr, TcpStream};

/// So many pictures are drawn before the first of them has to be there. The graphics card and the processor work at the
/// same time then.
const AHEAD: usize = 3;

/// The box that a video has to fit into, in pixels.
const LARGEST: [f64; 2] = [1280., 720.];

/// As large as it fits, in even numbers: a video keeps the color of four pixels together.
fn fitted(shape: [f64; 2], most: f64) -> ([u32; 2], f64) {
    let zoom = (LARGEST[0] / shape[0]).min(LARGEST[1] / shape[1]).min(most);
    (shape.map(|side| ((side * zoom / 2.).round() as u32 * 2).max(16)), zoom)
}

/// The box between those of two moments.
fn between(windows: &[(u64, Bounds)], after: u64) -> Bounds {
    let next = windows.partition_point(|(at, _)| *at < after).min(windows.len() - 1);
    let ((from, a), (to, b)) = (windows[next.saturating_sub(1)], windows[next]);
    let share = if to > from { (after.max(from) - from) as f32 / (to - from) as f32 } else { 1. };
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * share.min(1.))
}

impl<G: Game> Host<G> {
    /// Compute the ticks of a strip once more and send a picture of each to a port of this computer. First comes a line
    /// with the `token`, the size and the pictures in a second, then a 1 before the pixels of each picture, four bytes
    /// for a pixel, and a 0 in the end. It is all of the picture, or the part around somebody if that was asked for by
    /// name.
    pub(crate) fn clip(&mut self, strip: &Strip, to: &Value) -> Result<Value> {
        let (Some(port), Some(token)) =
            (to["port"].as_u64().and_then(|port| u16::try_from(port).ok()), to["token"].as_str())
        else {
            return Err(Fault::new("a clip needs the `port` and the `token` of whoever makes the video")
                .fix("`agentengine film --clip` does this"));
        };
        let whole = self.size.map(f64::from);
        let window = strip.windows.first().map_or(whole, |(_, b)| [b[2] - b[0], b[3] - b[1]].map(f64::from));
        // A part becomes larger than it was, but a small window does not.
        let (size, zoom) = fitted(window, if strip.windows.is_empty() { 1. } else { 24. });
        let (sight, overlays) = (strip.wish.sight.clone(), strip.wish.overlays.clone());
        let shot = Shot {
            sight,
            overlays,
            exact: false,
            ..Shot::new(if strip.windows.is_empty() { size } else { self.size })
        };
        let failed = |e: std::io::Error| Fault::new(format!("the video takes no pictures any more: {e}"));
        let mut out = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).map_err(failed)?;
        let rate = agentengine_core::Tick::RATE;
        writeln!(out, "{token} {} {} {rate}", size[0], size[1]).map_err(failed)?;
        let Some(tape) = self.history.take() else { return Err(Fault::new("the game does not remember these ticks")) };
        let ticks = (strip.ticks as usize).min(tape.len());
        let (mut frames, mut coming) = (0_u64, VecDeque::new());
        let mut send = |host: &mut Self, picture| {
            let pixels = host.arrived(picture)?;
            out.write_all(&[1]).and_then(|()| out.write_all(&pixels)).map_err(failed)
        };
        let done = self.replay_last(&tape, ticks, &mut |_| Ok(()), &mut |host, moment| {
            if moment.left >= ticks {
                return Ok(true);
            }
            let mut shot = shot.clone();
            if !strip.windows.is_empty() {
                shot.part = Some(part(between(&strip.windows, (ticks - moment.left) as u64), size, zoom, shot.size));
            }
            let picture = host.compose(&shot)?;
            if picture.kept() != size {
                return Err(Fault::new("the pictures of the video are not equally large"));
            }
            coming.push_back(host.develop_ahead(picture)?);
            frames += 1;
            if coming.len() > AHEAD
                && let Some(first) = coming.pop_front()
            {
                send(host, first)?;
            }
            Ok(true)
        });
        self.history = Some(tape);
        done?;
        coming.into_iter().try_for_each(|picture| send(self, picture))?;
        out.write_all(&[0]).map_err(failed)?;
        Ok(json!({"frames": frames, "size": size, "rate": rate}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_even_and_goes_smoothly_with_somebody() {
        assert_eq!(fitted([1920., 1080.], 1.), ([1280, 720], 2. / 3.));
        assert_eq!(fitted([1280., 801.], 1.).0, [1150, 720]);
        // A small window stays small, and a part of it does not.
        assert_eq!((fitted([640., 360.], 1.).0, fitted([100., 90.], 24.).0), ([640, 360], [800, 720]));
        let windows = [(0, [0., 0., 10., 10.]), (4, [8., 4., 18., 14.]), (8, [8., 4., 18., 14.])];
        let at = |after| between(&windows, after);
        assert_eq!((at(0), at(1), at(9)), (windows[0].1, [2., 1., 12., 11.], windows[2].1));
        assert_eq!(between(&windows[..1], 7), windows[0].1);
    }
}
