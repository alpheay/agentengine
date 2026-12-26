//! The name that was probably meant.

/// Advice for a name that does not exist: the one that was probably meant, or all.
pub fn closest<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> String {
    let known: Vec<&str> = known.collect();
    let lower = name.to_lowercase();
    let best = known.iter().map(|k| (distance(&lower, &k.to_lowercase()), *k)).min();
    match best {
        Some((far, best)) if far <= 1 + name.len() / 5 => format!("did you mean `{best}`?"),
        None => String::new(),
        _ if known.len() <= 24 => format!("use one of: {}", known.join(", ")),
        _ => format!("use one of {}: {}, ...", known.len(), known[..16].join(", ")),
    }
}

/// How many letters have to change. Two that have changed places count once.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let first: Vec<usize> = (0..=b.len()).collect();
    let (mut before, mut row) = (first.clone(), first);
    for i in 0..a.len() {
        let mut next = vec![i + 1];
        for j in 0..b.len() {
            let change = row[j] + usize::from(a[i] != b[j]);
            let mut least = change.min(row[j + 1] + 1).min(next[j] + 1);
            if i > 0 && j > 0 && a[i] == b[j - 1] && a[i - 1] == b[j] {
                least = least.min(before[j - 1] + 1);
            }
            next.push(least);
        }
        (before, row) = (row, next);
    }
    row[b.len()]
}

#[test]
fn only_a_name_that_is_near_was_meant() {
    let near = |name: &str, known: &[&str]| closest(name, known.iter().copied());
    assert_eq!(near("mehs", &["mesh", "sky"]), "did you mean `mesh`?");
    assert_eq!(near("thurst", &["trust", "thrust"]), "did you mean `thrust`?");
    assert_eq!(near("aperture", &["picture"]), "use one of: picture");
    assert_eq!(near("lods", &["body"]), "use one of: body");
}
