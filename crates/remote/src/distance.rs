//! `distance(player, door)` stands where a path stands, for how far two things are apart.

/// The two things, or why they cannot be read. `None` when this is a path.
pub fn distance(path: &str) -> Option<Result<[String; 2], String>> {
    let inner = path.trim().strip_prefix("distance(")?;
    let Some(inner) = inner.strip_suffix(')') else { return Some(Err(format!("`{path}` has no `)` at its end"))) };
    let mut deep = 0;
    let parts: Vec<&str> = inner
        .split(|c| {
            deep += i32::from(c == '[') - i32::from(c == ']');
            c == ',' && deep == 0
        })
        .map(str::trim)
        .collect();
    Some(match parts[..] {
        [one, other] if !one.is_empty() && !other.is_empty() => Ok([one.to_owned(), other.to_owned()]),
        _ => Err(format!("`{path}` needs two things, such as `distance(player, door)`")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_things_are_apart() {
        let two = |text: &str| distance(text).map(|two| two.ok().map(|two| two.join("|")));
        assert_eq!(two("distance(player, door)"), Some(Some("player|door".into())));
        assert_eq!(two("distance(enemy*,[1, 2, 3])"), Some(Some("enemy*|[1, 2, 3]".into())));
        assert_eq!(
            (two("distance(player)"), two("distance(a, b"), two("distance(a, )")),
            (Some(None), Some(None), Some(None))
        );
        assert_eq!((two("player/distance"), two("distance")), (None, None));
    }
}
