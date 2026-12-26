//! What a shot or a film shall show, read from its options.
use crate::args::Args;
use crate::problem::Result;
use crate::step::{Action, Step};
use serde_json::{Map, Value, json};

/// `--around PATH`, `--crop X,Y,W,H`, `--zoom N` and `--fine N` of a shot.
pub fn part(args: &mut Args) -> Result<Map<String, Value>> {
    let mut part = Map::new();
    let (around, zoom, crop) = (args.text("--around")?, args.number::<f64>("--zoom")?, args.text("--crop")?);
    if around.is_some() && crop.is_some() {
        return Err(args.wrong("`--around` and `--crop` exclude each other".into()));
    }
    part.extend(around.map(|name| ("around".to_owned(), name.into())));
    part.extend(zoom.map(|zoom| ("zoom".to_owned(), zoom.into())));
    part.extend(args.number::<u32>("--fine")?.map(|count| ("fine".to_owned(), count.into())));
    if let Some(text) = crop {
        let sides: Vec<f64> = text.split([',', 'x']).filter_map(|side| side.trim().parse().ok()).collect();
        if sides.len() != 4 || text.split([',', 'x']).count() != 4 {
            let cause = format!("`--crop` needs left, top, width and height in pixels, not `{text}`");
            return Err(args
                .wrong(cause)
                .fix("such as `--crop 400,200,320,180`; `inspect` tells the `rect` of each entity"));
        }
        part.insert("crop".into(), sides.into());
    }
    Ok(part)
}

/// `10s` or `600`: a number alone counts ticks, as everywhere in a script.
pub fn time(args: &Args, text: &str) -> Result<u64> {
    let ticks = match text.parse::<u64>() {
        Ok(ticks) => ticks,
        Err(_) => (crate::args::duration(text)?.as_secs_f64() * 60.).round() as u64,
    };
    if ticks == 0 {
        return Err(args.wrong(format!("`{text}` is no time")).fix("such as `10s`, or `600` for as many ticks"));
    }
    Ok(ticks)
}

/// The options of `film`.
pub fn film(args: &mut Args, view: Value, overlays: Vec<String>) -> Result<Value> {
    let (around, whole) = (args.text("--around")?, args.flag("--whole"));
    let (frames, every) = (args.number::<u64>("--frames")?, args.number::<u64>("--every")?);
    let at = args.list("--at")?;
    let last = args.text("--last")?.map(|text| time(args, &text)).transpose()?;
    let clip = args.flag("--clip");
    if around.is_some() && whole {
        return Err(args.wrong("`--around` and `--whole` exclude each other".into()));
    }
    if usize::from(frames.is_some()) + usize::from(every.is_some()) + usize::from(!at.is_empty()) > 1 {
        return Err(args.wrong("only one of `--frames`, `--every` and `--at` can choose the pictures".into()));
    }
    let tick = |text: &String| match text.strip_prefix('+') {
        Some(after) if after.parse::<u64>().is_ok() => Ok(json!(text)),
        None if text.parse::<u64>().is_ok() => Ok(json!(text.parse::<u64>().unwrap_or_default())),
        _ => Err(args
            .wrong(format!("`{text}` is no tick"))
            .fix("write `--at 1362,1370`, or `--at +4,+12` from the start")),
    };
    let at = at.iter().map(tick).collect::<Result<Vec<_>>>()?;
    let mut wish = Map::new();
    let mut add = |key: &str, value: Value, given: bool| wish.extend(given.then(|| (key.to_owned(), value)));
    add("view", view.clone(), !view.is_null());
    add("overlays", overlays.clone().into(), !overlays.is_empty());
    add("around", around.clone().into(), around.is_some());
    add("whole", true.into(), whole);
    add("frames", frames.into(), frames.is_some());
    add("every", every.into(), every.is_some());
    add("at", at.clone().into(), !at.is_empty());
    add("last", last.into(), last.is_some());
    add("clip", true.into(), clip);
    Ok(wish.into())
}

/// How many ticks pass in these steps at least.
pub fn ticks(steps: &[Step]) -> u64 {
    let of = |step: &Step| match &step.action {
        Action::Step { count, .. }
        | Action::Bot { count, .. }
        | Action::Press { count, .. }
        | Action::Send { count: Some(count), .. } => *count,
        Action::Repeat { count, steps } => count.saturating_mul(ticks(steps)),
        Action::Motion { steps, .. } | Action::Trace { steps, .. } => ticks(steps),
        Action::If { then, other, .. } => ticks(then).min(ticks(other)),
        _ => 0,
    };
    steps.iter().map(of).fold(0, u64::saturating_add)
}

/// The steps, and the names of the strip and of the video. As a command of its own the steps are in quotes, or not even
/// there. What has happened already needs none.
pub fn script(args: &mut Args, last: bool) -> Result<(String, Option<String>, Option<String>)> {
    let mut words: Vec<String> = args.rest()?.into_iter().map(|word| word.text).collect();
    let is_file = |word: &String, ending: &str| word.ends_with(ending) && !word.contains([' ', ';']);
    let clip = words.iter().position(|word| is_file(word, ".mp4")).map(|at| words.remove(at));
    if last {
        let steps = words.len() > 1 || words.iter().any(|word| word.contains([' ', ';', '{']));
        if steps {
            let cause = format!("`--last` shows what has happened already, so it has no use for `{}`", words[0].trim());
            return Err(args.wrong(cause).fix("`film { STEPS }` plays steps and shows them"));
        }
        return Ok((String::new(), words.pop(), clip));
    }
    let block = words.iter().position(|word| word.trim_start().starts_with('{'));
    let is_script = |word: &String| word.trim().contains([' ', ';']);
    // Beside a block, or a script in quotes, there is only the name. Without them it is told by its ending.
    let file = match block {
        Some(at) if words.len() == 2 => Some(words.remove(1 - at)),
        Some(_) => None,
        None if words.len() == 2 && is_script(&words[0]) && !is_script(&words[1]) => words.pop(),
        None => words.pop_if(|word| is_file(word, ".png")),
    };
    if words.is_empty() {
        let problem = args.wrong("`film` needs steps to play, or `--last`".into());
        return Err(problem.fix(
            "such as `film { send jump; step 40 }`, `film { step 30 } strip.png --around hero`, or `film --last 10s` for \
             what has just happened",
        ));
    }
    Ok((words.join(" "), file, clip))
}

/// Whether this names a picture that exists, or with a `*` some. `front,top` and `prefab:crate` are views.
pub fn is_picture(word: &str) -> bool {
    let word = word.to_lowercase();
    !word.contains(',') && ([".png", ".jpg", ".jpeg"].iter().any(|ending| word.ends_with(ending)) || word.contains('*'))
}

/// Whether there is such a step among these.
pub fn is_in(steps: &[Step], is_it: &dyn Fn(&Action) -> bool) -> bool {
    steps.iter().any(|step| match &step.action {
        action if is_it(action) => true,
        Action::Repeat { steps, .. }
        | Action::While { steps, .. }
        | Action::Motion { steps, .. }
        | Action::Trace { steps, .. }
        | Action::Film { steps, .. } => is_in(steps, is_it),
        Action::If { then, other, .. } => is_in(then, is_it) || is_in(other, is_it),
        _ => false,
    })
}

/// What has happened already: `--ticks 120..180` by the numbers of the ticks, or `--last 5s`.
pub fn past(args: &mut Args) -> Result<Value> {
    let (ticks, last) = (args.text("--ticks")?, args.text("--last")?);
    if let Some(last) = last {
        if ticks.is_some() {
            return Err(args.wrong("`--ticks` and `--last` do not go together".into()));
        }
        return Ok(json!({"last": time(args, &last)?}));
    }
    let Some(ticks) = ticks else { return Ok(Value::Null) };
    let number = |text: &str| text.trim().parse::<u64>().ok();
    let ends = match ticks.split_once("..") {
        Some((from, to)) => number(from).zip(number(to.trim_start_matches('='))),
        None => number(&ticks).map(|tick| (tick, tick)),
    };
    match ends.filter(|(from, to)| from <= to) {
        Some((from, to)) => Ok(json!({"ticks": [from, to]})),
        None => Err(args.wrong(format!("`{ticks}` is not from one tick to another")).fix("such as `--ticks 120..180`")),
    }
}
