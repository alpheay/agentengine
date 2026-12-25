//! The name that was probably meant. The folder `kits` takes this file too, so it needs nothing else.

/// Advice for a name that does not exist: the one that was probably meant, or all.
pub fn closest(name: &str, known: &[&str]) -> String {
    let best = known.iter().map(|k| (distance(name, k), *k)).min();
    match best {
        Some((far, best)) if far <= 1 + name.len() / 4 => format!("did you mean `{best}`?"),
        _ => format!("use one of: {}", known.join(", ")),
    }
}

/// How many letters have to change. A swap of two neighbours is one mistake, and a common one.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let change = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut least = change.min(rows[i - 1][j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(rows[i - 2][j - 2] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}
