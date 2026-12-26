//! Ticks and pictures in turns, and how long each took. `examples/pace.rs` compares two programs by it.
use crate::game::Game;
use crate::host::{Host, known, size, whole};
use crate::picture::Shot;
use agentengine_core::Result;
use agentengine_reflect::{Value, json};
use std::time::{Duration, Instant};

impl<G: Game> Host<G> {
    /// `{"count": 30, "size": [1920, 1080]}`. No picture is brought back or written, so it takes a tenth of the time of
    /// as many `shot`s.
    pub(crate) fn pace_verb(&mut self, args: &Value) -> Result<Value> {
        known(args, "pace", &["count", "size"])?;
        self.can_draw()?;
        let shot = Shot::new(size(args)?.unwrap_or(self.size));
        let ms = |time: Duration| time.as_secs_f64() * 1e3;
        let mut all = Vec::new();
        for _ in 0..whole(args, "count", 30)? {
            self.step();
            if let Some(fault) = &self.session.broken {
                return Err(fault.clone());
            }
            self.session.forget_told();
            let began = Instant::now();
            let picture = self.prepare(&shot)?;
            let composed = began.elapsed();
            let recorded = self.paint(picture)?;
            self.spent = vec![("compose (processor)".into(), composed), ("record (processor)".into(), recorded)];
            let times = self.painter()?.times();
            self.spent.extend(times);
            let frame = self.spent.iter().map(|(name, time)| json!({"pass": name, "ms": ms(*time)}));
            all.push(json!({"tick": ms(self.session.last_time()), "frame": frame.collect::<Vec<_>>()}));
        }
        Ok(all.into())
    }
}
