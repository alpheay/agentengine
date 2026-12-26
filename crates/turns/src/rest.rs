//! Tells whether what this process has started still works, or only waits: for a test that hangs, or for another cargo
//! in the same folder. Nobody else should wait for that.
use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// So often it looks.
const LOOK: Duration = Duration::from_secs(10);
/// So long without work is a rest.
const LONG: Duration = Duration::from_secs(60);
/// Less than this in one look is no work, only somebody who asks whether it goes on.
const WORK: f64 = 0.1;

pub struct Rest {
    looked: Instant,
    worked: Instant,
    seconds: f64,
}

impl Rest {
    pub fn new() -> Self {
        Self { looked: Instant::now(), worked: Instant::now(), seconds: 0. }
    }
    /// Whether there was no work for long. Call it again and again.
    pub fn is_long(&mut self) -> bool {
        if self.looked.elapsed() > LOOK {
            self.looked = Instant::now();
            let list = Command::new("ps").args(["-axo", "pid=,ppid=,time="]).stdin(Stdio::null()).output();
            let list = list.map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default();
            let seconds = below(&list, std::process::id());
            // It is less when a process has ended, and without `ps` nobody knows.
            if (seconds - self.seconds).abs() > WORK || list.is_empty() {
                self.worked = Instant::now();
            }
            self.seconds = seconds;
        }
        self.worked.elapsed() > LONG
    }
}

/// Seconds of a processor that the threads of this process have used, without those that it has started. `None` where
/// nobody can tell.
pub fn seconds(process: u32) -> Option<f64> {
    let out =
        Command::new("ps").args(["-o", "time=", "-p", &process.to_string()]).stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    Some(text.trim()).filter(|text| !text.is_empty()).map(time)
}

/// Seconds of a processor that everything below this process has used.
fn below(list: &str, root: u32) -> f64 {
    let mut children: BTreeMap<u32, Vec<(u32, f64)>> = BTreeMap::new();
    for line in list.lines() {
        let mut words = line.split_whitespace();
        let mut number = || words.next()?.parse::<u32>().ok();
        let (Some(pid), Some(parent)) = (number(), number()) else { continue };
        children.entry(parent).or_default().push((pid, time(words.next().unwrap_or_default())));
    }
    let (mut open, mut sum) = (vec![root], 0.);
    while let Some(parent) = open.pop() {
        for (pid, seconds) in children.remove(&parent).unwrap_or_default() {
            sum += seconds;
            open.push(pid);
        }
    }
    sum
}

/// `1-02:03:04`, `02:03:04` or `3:04.05`.
fn time(text: &str) -> f64 {
    let (days, rest) = text.split_once('-').unwrap_or(("0", text));
    let parts = rest.split(':').map(|part| part.parse::<f64>().unwrap_or_default());
    days.parse::<f64>().unwrap_or_default() * 86_400. + parts.fold(0., |sum, part| sum * 60. + part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_of_all_below_counts() {
        let list =
            "  1  0 5:00.00\n 10  1 0:01.50\n 11 10 1:02.25\n 12 11 01:00:00\n 13  1 9:00.00\n 14 12 1-00:00:01\nps\n";
        assert_eq!(below(list, 10), 62.25 + 3600. + 86_401.);
        assert_eq!(below(list, 14), 0.);
    }
}
