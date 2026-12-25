//! The report for somebody who reads it, and for a program.
use super::{Critique, Flaw, Flaws, Topic};
use agentengine_core::{Fault, Result, Tick};
use agentengine_reflect::{Value, closest, json};
use std::fmt::{self, Display, Formatter};

/// How sure it is, in a word.
fn sure(flaw: &Flaw) -> &'static str {
    match flaw.sure {
        sure if sure >= 0.9 => "sure",
        sure if sure >= super::SURE => "likely",
        _ => "maybe",
    }
}

/// `a`, `b` and 3 more.
pub fn names(first: &str, others: &[String]) -> String {
    let quoted = |name: &str| format!("`{name}`");
    match others {
        [] => quoted(first),
        [one] => format!("{} and {}", quoted(first), quoted(one)),
        [one, rest @ ..] => format!("{}, {} and {} more", quoted(first), quoted(one), rest.len()),
    }
}

impl Display for Flaw {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let level = if self.is_bad() { "BAD " } else { "note" };
        write!(f, "{level} {:<9} {} ({})", self.about.name(), self.what, sure(self))?;
        if !self.others.is_empty() {
            write!(f, "\n     also {}", names(&self.others[0], &self.others[1..]))?;
        }
        let mut places = Vec::new();
        if !self.place.is_empty() {
            places.push(self.place.clone());
        }
        if self.tick > 0 {
            places.push(format!("tick {}", self.tick));
        }
        if let Some([x, y, w, h]) = self.at {
            let window = self.window.map_or_else(String::new, |[w, h]| format!(" of {w}x{h}"));
            places.push(format!("at {x},{y}{window} size {w}x{h}"));
        }
        if !places.is_empty() {
            write!(f, "\n     {}", places.join(", "))?;
        }
        write!(f, "\n     fix: {}", self.fix)?;
        if !self.seek.is_empty() {
            write!(f, "\n     pieces: `agentengine kits {}`", self.seek)?;
        }
        Ok(())
    }
}

impl Display for Critique {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let [first, last] = self.ticks;
        let bad = self.flaws.iter().filter(|one| one.is_bad()).count();
        let seconds = (last + 1).saturating_sub(first) as f64 * Tick::DT;
        write!(f, "ticks {first} to {last} ({seconds:.1} s), {}x{}: ", self.size[0], self.size[1])?;
        match (bad, self.flaws.len() - bad) {
            (0, 0) => writeln!(f, "nothing was found")?,
            (0, notes) => writeln!(f, "nothing bad, notes: {notes}")?,
            (bad, notes) => writeln!(f, "bad: {bad}, notes: {notes}")?,
        }
        for flaw in &self.flaws {
            writeln!(f, "{flaw}")?;
        }
        if !self.questions.is_empty() {
            writeln!(f, "Look at the pictures and answer by eye:")?;
        }
        for (i, question) in self.questions.iter().enumerate() {
            writeln!(f, "{:2}. {question}", i + 1)?;
        }
        Ok(())
    }
}

impl Flaw {
    pub fn to_value(&self) -> Value {
        let mut value = json!({
            "about": self.about.name(),
            "fault": self.fault,
            "bad": self.is_bad(),
            "weight": crate::inspect::round(self.weight, 2),
            "sure": crate::inspect::round(self.sure, 2),
            "tick": self.tick,
            "what": self.what,
            "fix": self.fix,
        });
        for (key, text) in [("entity", &self.entity), ("place", &self.place), ("seek", &self.seek)] {
            if !text.is_empty() {
                value[key] = text.as_str().into();
            }
        }
        if !self.others.is_empty() {
            value["others"] = json!(self.others);
        }
        if let Some(rect) = self.at {
            value["at"] = json!(rect);
        }
        if let Some(window) = self.window {
            value["window"] = json!(window);
        }
        if self.longer {
            value["longer"] = true.into();
        }
        value
    }
}

impl Critique {
    /// All of it as JSON, as `agentengine critic --json` prints it.
    pub fn to_value(&self) -> Value {
        json!({
            "good": self.is_good(),
            "ticks": self.ticks,
            "size": self.size,
            "flaws": self.flaws.iter().map(Flaw::to_value).collect::<Vec<_>>(),
            "questions": self.questions,
            "flat": self.facts.flat,
            "moments": self.facts.moments.iter().map(|(tick, what)| json!([tick, what])).collect::<Vec<_>>(),
        })
    }
    /// From JSON, with the same faults put together.
    pub(super) fn from_value(value: &Value) -> Result<Self> {
        let numbers =
            |value: &Value| -> Vec<i64> { value.as_array().into_iter().flatten().filter_map(Value::as_i64).collect() };
        let pair = |value: &Value| match numbers(value)[..] {
            [a, b] => Some([a.max(0) as u64, b.max(0) as u64]),
            _ => None,
        };
        let missing = |what: &str| Fault::new(format!("the critique has no `{what}`"));
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let mut all = Self {
            ticks: pair(&value["ticks"]).ok_or_else(|| missing("ticks"))?,
            size: pair(&value["size"]).ok_or_else(|| missing("size"))?.map(|side| side as u32),
            ..Self::default()
        };
        let mut flaws = Flaws::default();
        for one in value["flaws"].as_array().into_iter().flatten() {
            let name = one["about"].as_str().unwrap_or_default();
            let about = Topic::ALL.into_iter().find(|topic| topic.name() == name).ok_or_else(|| {
                Fault::new(format!("there is no topic `{name}`"))
                    .fix(closest(name, Topic::ALL.into_iter().map(Topic::name)))
            })?;
            let number = |key: &str| one[key].as_f64().unwrap_or(0.);
            let rect = <[i64; 4]>::try_from(numbers(&one["at"])).ok();
            let list = |key: &str| one[key].as_array().into_iter().flatten().map(text).collect::<Vec<_>>();
            let mut flaw = Flaw::new(about, &text(&one["fault"]), number("weight"), number("sure"))
                .of(text(&one["entity"]))
                .at(one["tick"].as_u64().unwrap_or(0), rect.map(|rect| rect.map(|side| side as i32)))
                .what(text(&one["what"]))
                .fix(text(&one["fix"]))
                .seek(text(&one["seek"]));
            (flaw.place, flaw.others) = (text(&one["place"]), list("others"));
            flaw.window = pair(&one["window"]).map(|window| window.map(|side| side as u32));
            flaw.longer = one["longer"] == true;
            flaws.add(flaw);
        }
        all.flaws = flaws.0;
        all.tidy();
        all.questions = value["questions"].as_array().into_iter().flatten().map(text).collect();
        for one in value["moments"].as_array().into_iter().flatten() {
            all.facts.moments.push((one[0].as_u64().unwrap_or(0), text(&one[1])));
        }
        Ok(all)
    }
}
