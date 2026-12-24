//! Effects as TOML files. Every mistake has its line.
use crate::Effect;
use agentengine_core::table::{self, Problems};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Reader, Reflect, Value};

/// Read an effect. `path` only names the file in the faults, of which there is one for each mistake.
pub fn read(path: &str, text: &str) -> Result<Effect, Vec<Fault>> {
    // Another ending would be read as JSON.
    let name = if path.ends_with(".toml") { path.to_owned() } else { format!("{path}.toml") };
    let own = |mut faults: Vec<Fault>| {
        faults.iter_mut().for_each(|fault| path.clone_into(&mut fault.file));
        faults
    };
    let value: Value = table::parse(&name, text).map_err(own)?;
    let mut reader = Reader::strict();
    let effect = Effect::from_value(&value, &mut reader);
    let mut problems = Problems::default();
    for problem in reader.take_problems() {
        let mut key = problem.path.replace('/', ".");
        // A name that does not exist is not part of the path yet, but has a line of its own.
        if let Some((_, unknown)) = problem.cause.split_once(" has no `") {
            key = format!("{key}.{}", unknown.trim_end_matches('`')).trim_start_matches('.').to_owned();
        }
        problems.at(key, problem.cause.replace("`Source`", "an emitter"), problem.fix);
    }
    if let Some(effect) = &effect {
        effect.check(&mut problems);
    }
    let faults = own(problems.faults(&name, text));
    match effect {
        Some(effect) if faults.is_empty() => Ok(effect),
        _ if faults.is_empty() => Err(vec![Fault::new("the effect cannot be read").at(path, 0)]),
        _ => Err(faults),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faults(text: &str) -> Vec<(u32, String, String)> {
        read("effects/test.toml", text).unwrap_err().into_iter().map(|f| (f.line, f.cause, f.fix)).collect()
    }
    #[test]
    fn mistakes_name_their_line_and_the_closest_key() {
        let text = "duration = 2\n\n[emitters.smoke]\nraet = 10\nsize = 0\nshape = { spere = {} }\n";
        let all = faults(text);
        let has = |line, part: &str| all.iter().any(|f| f.0 == line && (f.1.contains(part) || f.2.contains(part)));
        assert!(has(4, "did you mean `rate`?"), "{all:?}");
        assert!(has(6, "`sphere`"), "{all:?}");
        let all =
            faults("[emitters.a]\nrate = 1\nsize = 0\ncolor = \"#ff000000\"\n\n[emitters.b.after]\nemitter = \"c\"\n");
        assert_eq!(all.iter().map(|f| f.0).collect::<Vec<_>>(), [3, 4, 7], "{all:?}");
        assert_eq!(faults("a = \n")[0].0, 1);
        assert_eq!(read("effects/fire", "a = \n").unwrap_err()[0].file, "effects/fire");
    }
    #[test]
    fn a_chain_must_have_a_beginning() {
        let all = faults("[emitters.a.after]\nemitter = \"b\"\n[emitters.b.after]\nemitter = \"a\"\n");
        assert_eq!(all.len(), 2);
        assert!(all[0].1.contains("leads back"));
    }
    #[test]
    fn what_is_shown_can_be_read_again() {
        let text = "[emitters.a]\nrate = 5\nshape = { cone = { angle = 30 } }\ncolor = { any = [\"red\", \"blue\"] }\n\
            size = { value = [1, 2], over_life = [0, 1] }\ndraw = { stretched = {} }\ncollide = {}\ntrail = {}\n";
        let effect = read("a.toml", text).unwrap();
        assert_eq!(agentengine_reflect::parse::<Effect>(&effect.to_value()).unwrap(), effect);
    }
}
