//! The JSON that Aseprite writes beside a sprite sheet, as a hash or as an array.
use crate::file::{At, File};
use crate::sheet::{Clip, Frame, FrameInfo, Frames, Mode, Sheet};
use agentengine_core::{Result, Vec2};

/// The tags become clips, and their durations stay. A slice called `pivot` gives the pivot.
pub(crate) fn read(path: &str, text: &str) -> Result<(Sheet, Vec<FrameInfo>)> {
    let file = File { path, text };
    let value = file.parse()?;
    let root = At::new(file, &value);
    let list = root.get("frames").ok_or_else(|| {
        root.fault("this is not a sprite sheet of Aseprite: it has no `frames`", "export it with \"JSON Data\"")
    })?;
    let listed: Vec<(String, At<'_>)> = if list.value.is_array() {
        let name = |at: &At<'_>| at.get("filename").and_then(|n| n.value.as_str()).unwrap_or_default().to_owned();
        list.items()?.into_iter().map(|at| (name(&at), at)).collect()
    } else {
        list.entries()?.into_iter().map(|(name, at)| (name.to_owned(), at)).collect()
    };

    let mut sheet = Sheet::default();
    let mut seconds = Vec::new();
    let mut frames = Vec::new();
    let rect = |at: At<'_>| -> Result<[i32; 4]> {
        Ok([at.need("x")?.whole()?, at.need("y")?.whole()?, at.need("w")?.whole()?, at.need("h")?.whole()?])
    };
    let centre = Vec2::new(0.5, 0.5);
    for (name, at) in &listed {
        if at.get("rotated").is_some_and(|r| r.value.as_bool() == Some(true)) {
            return Err(at.fault("the frame is stored turned", "export the sheet without rotation"));
        }
        let cut = rect(at.need("frame")?)?;
        let whole = match at.get("sourceSize") {
            Some(size) => [size.need("w")?.whole()?, size.need("h")?.whole()?],
            None => [cut[2], cut[3]],
        };
        let offset = match at.get("spriteSourceSize") {
            Some(place) => [place.need("x")?.whole()?, place.need("y")?.whole()?],
            None => [0, 0],
        };
        let duration = at.get("duration").map_or(Ok(100.), |d| d.number())?;
        if duration <= 0. {
            return Err(at.fault("the frame lasts no time", "give it a duration in Aseprite"));
        }
        seconds.push((duration / 1000.) as f32);
        frames.push(FrameInfo { name: name.clone(), rect: cut, whole, offset, pivot: centre });
    }

    let meta = root.get("meta");
    let listed = |name: &str| meta.as_ref().and_then(|m| m.get(name)).map_or(Ok(Vec::new()), |list| list.items());
    for tag in listed("frameTags")? {
        let (from, to) = (tag.need("from")?.whole()?, tag.need("to")?.whole()?);
        if from < 0 || to < from || to as usize >= frames.len() {
            return Err(tag.fault(format!("there are no frames {from} to {to}"), "export the sheet again"));
        }
        let mut order: Vec<u32> = (from as u32..=to as u32).collect();
        let direction = tag.get("direction").map_or(Ok("forward"), |d| d.text())?;
        let mode = match direction {
            "forward" | "reverse" => Mode::Loop,
            "pingpong" | "pingpong_reverse" => Mode::PingPong,
            other => {
                return Err(tag.fault(format!("the direction `{other}` is not known"), "use forward or pingpong"));
            }
        };
        if direction.ends_with("reverse") {
            order.reverse();
        }
        // Aseprite writes `repeat` as text, and only for tags that end.
        let repeat = tag.get("repeat").and_then(|r| r.value.as_str().map_or(r.value.as_u64(), |t| t.parse().ok()));
        let mode = if repeat == Some(1) { Mode::Once } else { mode };
        let clip = Clip {
            seconds: order.iter().map(|i| seconds[*i as usize]).collect(),
            frames: Frames(order.into_iter().map(Frame::Number).collect()),
            fps: 10.,
            mode,
            ..Clip::default()
        };
        sheet.clips.insert(tag.need("name")?.text()?.to_owned(), clip);
    }
    if sheet.clips.is_empty() && frames.len() > 1 {
        let all = (0..frames.len() as u32).collect();
        sheet.clips.insert("all".into(), Clip { frames: all, fps: 10., seconds, ..Clip::default() });
    }
    for slice in listed("slices")? {
        if slice.get("name").and_then(|n| n.value.as_str().map(str::to_lowercase)).as_deref() != Some("pivot") {
            continue;
        }
        // A key holds from its frame on.
        for key in slice.need("keys")?.items()? {
            let start = key.need("frame")?.whole()?.max(0) as usize;
            let bounds = rect(key.need("bounds")?)?;
            let point = match key.get("pivot") {
                Some(p) => [p.need("x")?.number()?, p.need("y")?.number()?],
                None => [f64::from(bounds[2]) / 2., f64::from(bounds[3]) / 2.],
            };
            for frame in frames.iter_mut().skip(start) {
                let (x, y) = (f64::from(bounds[0]) + point[0], f64::from(bounds[1]) + point[1]);
                frame.pivot = Vec2::new(
                    (x / f64::from(frame.whole[0].max(1))) as f32,
                    (1. - y / f64::from(frame.whole[1].max(1))) as f32,
                );
            }
        }
    }
    Ok((sheet, frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = r#"{ "frames": {
  "hero 0.ase": {
    "frame": { "x": 0, "y": 0, "w": 10, "h": 16 }, "rotated": false, "trimmed": true,
    "spriteSourceSize": { "x": 3, "y": 0, "w": 10, "h": 16 }, "sourceSize": { "w": 16, "h": 16 }, "duration": 100 },
  "hero 1.ase": {
    "frame": { "x": 10, "y": 0, "w": 16, "h": 16 }, "rotated": false, "trimmed": false,
    "spriteSourceSize": { "x": 0, "y": 0, "w": 16, "h": 16 }, "sourceSize": { "w": 16, "h": 16 }, "duration": 250 }
 },
 "meta": { "app": "https://www.aseprite.org/", "image": "hero.png", "size": { "w": 26, "h": 16 },
  "frameTags": [
   { "name": "run", "from": 0, "to": 1, "direction": "pingpong" },
   { "name": "die", "from": 0, "to": 1, "direction": "reverse", "repeat": "1" } ],
  "slices": [ { "name": "pivot", "keys": [ { "frame": 0, "bounds": {"x": 7, "y": 14, "w": 2, "h": 2 } } ] } ]
 } }"#;

    #[test]
    fn tags_become_clips() {
        let (sheet, frames) = read("hero.json", EXPORT).unwrap();
        assert_eq!((frames[0].offset, frames[0].whole, frames[0].pivot), ([3, 0], [16, 16], Vec2::new(0.5, 0.0625)));
        let run = &sheet.clips["run"];
        assert_eq!((run.mode, &run.seconds[..]), (Mode::PingPong, &[0.1, 0.25][..]));
        let die = &sheet.clips["die"];
        assert_eq!((die.mode, &die.frames), (Mode::Once, &Frames::from([1, 0])));
    }

    #[test]
    fn a_fault_names_the_line() {
        let fault =
            read("hero.json", &EXPORT.replace("\"to\": 1, \"direction\": \"r", "\"to\": 7, \"direction\": \"r"));
        let fault = fault.unwrap_err();
        assert_eq!((fault.line, fault.file.as_str()), (12, "hero.json"));
        assert_eq!(read("hero.json", "{\n \"frames\": {\"a\": {\n}}}").unwrap_err().line, 2);
        assert_eq!(read("hero.json", "{\n \"frames\": {\n").unwrap_err().line, 3);
    }
}
