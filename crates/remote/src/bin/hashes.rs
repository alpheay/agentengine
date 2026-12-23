//! `hashes A B`: the first tick where the hash lists of two machines differ.
//!
//! Each file is a replay, or JSON with a hash by tick for each list:
//! `{"maths": {"tick 60": "00c0ffee00c0ffee"}}`. Exit code 0 when all agree, 1
//! when not, 2 when the comparison would prove nothing.
use agentengine_core::{Fault, Result, Tick};
use agentengine_sim::{Replay, first_difference};
use serde_json::Value;
use std::collections::BTreeSet;
use std::process::ExitCode;

type Hashes = Vec<(Tick, u64)>;

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let [a, b] = &files[..] else {
        eprintln!("usage: hashes A B");
        return ExitCode::from(2);
    };
    match read(a).and_then(|a| Ok((a, read(b)?))).and_then(|(a, b)| compare(&a, &b)) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::from(1),
        Err(fault) => {
            eprintln!("{fault}");
            ExitCode::from(2)
        }
    }
}

/// The hash lists of a file by name. A replay has one, without a name.
fn read(file: &str) -> Result<Vec<(String, Hashes)>> {
    let bytes = std::fs::read(file).map_err(|e| Fault::from(e).at(file, 0))?;
    let lists = match serde_json::from_slice::<Value>(&bytes) {
        Ok(json) => lists(&json).ok_or_else(|| Fault::new("neither a replay nor a list of hashes")),
        Err(_) => Replay::from_bytes(&bytes).map(|replay| vec![(String::new(), replay.hashes)]),
    };
    lists.map_err(|fault| fault.at(file, 0))
}

fn lists(json: &Value) -> Option<Vec<(String, Hashes)>> {
    let hash = |(tick, hash): (&String, &Value)| {
        let tick = Tick(tick.strip_prefix("tick ")?.parse().ok()?);
        Some((tick, u64::from_str_radix(hash.as_str()?, 16).ok()?))
    };
    let list = |(name, list): (&String, &Value)| {
        let mut hashes = list.as_object()?.iter().map(hash).collect::<Option<Hashes>>()?;
        hashes.sort_unstable();
        Some((name.clone(), hashes))
    };
    json.as_object()?.iter().map(list).collect()
}

/// Print one line for each list that differs and then a verdict. Returns how
/// many differ.
fn compare(a: &[(String, Hashes)], b: &[(String, Hashes)]) -> Result<usize> {
    let names = |lists: &[(String, Hashes)]| lists.iter().map(|(name, _)| name.clone()).collect::<BTreeSet<_>>();
    if names(a) != names(b) {
        return Err(Fault::new(format!("the files hold different lists: {:?} and {:?}", names(a), names(b))));
    }
    if a.is_empty() {
        return Err(Fault::new("the files hold no list of hashes"));
    }
    let (mut different, mut agreed) = (0, 0);
    for (name, a) in a {
        let Some((_, b)) = b.iter().find(|(other, _)| other == name) else { continue };
        let label = if name.is_empty() { String::new() } else { format!("{name}: ") };
        let ticks: BTreeSet<Tick> = a.iter().map(|(tick, _)| *tick).collect();
        let shared = b.iter().filter(|(tick, _)| ticks.contains(tick)).count();
        if shared == 0 {
            return Err(Fault::new(format!("{label}no tick has a hash in both files")));
        }
        match first_difference(a, b) {
            Some(found) => {
                different += 1;
                let before = found.agreed.map_or("nothing before it agrees".into(), |t| format!("tick {} agrees", t.0));
                println!(
                    "{label}first difference at tick {}: {:016x} and {:016x}, {before}",
                    found.tick.0, found.expected, found.found
                );
            }
            None => agreed += shared,
        }
    }
    match different {
        0 => println!("all {agreed} hashes agree"),
        _ => println!("{different} of {} lists differ", a.len()),
    }
    Ok(different)
}
