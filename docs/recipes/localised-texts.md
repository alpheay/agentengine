# How do I translate the texts of my game?

<!-- words: localisation, localization, translate, translation, i18n, language, languages, tr(), CSV, PO, string table, LocalizedString, German, French, texts -->

Put all texts into one file, by language and name, and ask for them with a function of your own. The language of the
player is kept with `step.keep`. The engine has no tables of its own for this.

```toml
# In `assets/texts.toml`:
[en]
coins = "{} of {} coins"
language = "Deutsch"
[de]
coins = "{} von {} Münzen"
language = "English"
```

```rust
// At the top of `src/state.rs`:
use std::collections::BTreeMap;
type Texts = BTreeMap<String, BTreeMap<String, String>>;
static TEXTS: Tuning<Texts> = Tuning::new("assets/texts.toml", include_str!("../assets/texts.toml"));
/// A text with its numbers put in. A name that is missing shows itself, so that somebody notices.
fn say(language: &str, name: &str, with: &[usize]) -> String {
    let text = TEXTS.get().get(language).and_then(|all| all.get(name));
    let text = text.map_or_else(|| format!("[{name}]"), String::clone);
    with.iter().fold(text, |text, number| text.replacen("{}", &number.to_string(), 1))
}
// In `settings`:
settings.tables.push(&TEXTS);
// In `struct State`:
pub language: String,
// In `new`, before `Ok(..)`:
let language = start.kept("language").unwrap_or("en".to_owned());
// In `Ok(Self { .. })` of `new`:
language,
// In `enum Command`:
Language(String),
// In `step`, with the other commands:
Command::Language(new) => {
    self.language.clone_from(new);
    step.keep("language", new.clone());
}
// In place of `ui.heading(format!("{} of {} coins", self.taken, self.taken as usize + coins));`:
ui.heading(say(&self.language, "coins", &[self.taken as usize, self.taken as usize + coins]));
if ui.id("language").button(say(&self.language, "language", &[])).clicked() {
    let other = if self.language == "en" { "de" } else { "en" };
    send.push(Command::Language(other.into()));
}
```

The button changes all texts at once, and a change of the file is seen while the game runs.

```sh
agentengine run "step 1; act coins/language click; step 2; expect language == de; ui coins; shot"
```
