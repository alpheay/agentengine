//! Draws the ball and the coins as squares on a line.
use crate::State;
use agentengine_core::{Fault, Result, Tick};
use agentengine_reflect::{Value, json};
use agentengine_remote::{Input, Picture, RenderSide};
use std::fs::File;
use std::io::BufWriter;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SKY: [u8; 3] = [150, 190, 230];
const BALL: [u8; 3] = [210, 50, 40];
const COIN: [u8; 3] = [240, 200, 60];
const LINE: [u8; 3] = [20, 20, 20];

pub struct Screen {
    seen: Arc<Mutex<(Tick, State)>>,
    keys: Vec<String>,
}

impl Screen {
    pub fn new(seen: Arc<Mutex<(Tick, State)>>) -> Self {
        Self { seen, keys: Vec::new() }
    }

    fn draw(&self, [width, height]: [u32; 2], middle: f64, lines: bool) -> Vec<u8> {
        let state = self.seen.lock().unwrap().1.clone();
        let scale = f64::from(height) / 5.0;
        let squares = [(state.ball.at, state.ball.height, BALL)];
        let squares: Vec<_> =
            squares.into_iter().chain(state.coins.values().map(|coin| (coin.at, 0.5, COIN))).collect();
        let mut pixels = Vec::new();
        for (y, x) in (0..height).flat_map(|y| (0..width).map(move |x| (y, x))) {
            let at = (f64::from(x) - f64::from(width) / 2.0) / scale + middle;
            let up = (f64::from(height) - f64::from(y)) / scale - 0.5;
            let hit = squares.iter().find(|(a, h, _)| (at - a).abs() < 0.2 && (up - h - 0.2).abs() < 0.2);
            let line = up < 0.0 || lines && (x % 20 == 0 || y % 20 == 0);
            pixels.extend(hit.map_or(if line { LINE } else { SKY }, |(_, _, color)| *color));
        }
        pixels
    }

    fn middle(view: Option<&Value>) -> Result<f64> {
        match view {
            None => Ok(0.0),
            Some(Value::String(name)) => match name.as_str() {
                "ball" => Ok(0.0),
                "far" => Ok(3.0),
                _ => Err(Fault::new(format!("there is no view `{name}`")).fix("use one of: ball, far")),
            },
            Some(place) => Ok(place["eye"][0].as_f64().unwrap_or(0.0)),
        }
    }
}

fn png(file: &mut File, [width, height]: [u32; 2], pixels: &[u8]) -> Result<()> {
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    let written = encoder.write_header().and_then(|mut writer| writer.write_image_data(pixels));
    written.map_err(|e| Fault::new(e.to_string()))
}

impl RenderSide for Screen {
    fn tick(&self) -> Tick {
        self.seen.lock().unwrap().0
    }
    fn shot(&mut self, file: &mut File, size: Option<[u32; 2]>) -> Result<()> {
        self.picture(file, &Picture { size, ..Picture::default() })
    }
    fn picture(&mut self, file: &mut File, picture: &Picture) -> Result<()> {
        let size = picture.size.unwrap_or([320, 180]);
        let lines = picture.overlays.iter().any(|name| name == "physics");
        png(file, size, &self.draw(size, Self::middle(picture.view.as_ref())?, lines))
    }
    fn sheet(&mut self, file: &mut File, views: &[String]) -> Result<()> {
        let middles = views.iter().map(|view| Self::middle(Some(&json!(view)))).collect::<Result<Vec<_>>>()?;
        // One below the other needs no copying of rows.
        let pixels: Vec<u8> = middles.iter().flat_map(|middle| self.draw([320, 180], *middle, false)).collect();
        png(file, [320, 180 * views.len() as u32], &pixels)
    }
    fn reload(&mut self) -> Vec<Fault> {
        Vec::new()
    }
    fn frame(&self) -> Vec<(String, Duration)> {
        vec![("squares".into(), Duration::from_micros(250))]
    }
    fn input(&mut self, input: Input) -> Result<()> {
        self.keys.push(format!("{input:?}"));
        Ok(())
    }
    fn other(&mut self, verb: &str, _args: &Value) -> Option<Result<Value>> {
        match verb {
            "inspect" => Some(Ok(json!([{"name": "ball", "pixels": [160, 90]}]))),
            "keys" => Some(Ok(json!(self.keys))),
            _ => None,
        }
    }
}
