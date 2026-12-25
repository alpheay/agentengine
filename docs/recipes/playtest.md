# How do I find out whether my level can be won, and how hard it is?

<!-- words: playtest, bot, bots, balance, difficulty, too hard, too easy, winnable, win rate, dead end, stuck, softlock, soft lock, QA, automated testing, monkey test, ML-Agents -->

`agentengine playtest` lets bots play for half a minute, which is hours of the game. They find crashes, places without a
way out and levels that nobody can win, each with a script that shows it, and tell how often a beginner, an average and
a good player win.

What counts as won says `fn playtest`, which a new game has. A bot finds by itself how to walk. Where that is not
enough, tell it what a player would want now: here the nearest coin, in a fight the nearest foe and `bot.press("strike")`.

```rust
// In place of `bot.score(self.taken);`:
bot.score(self.taken);
if let Some((_, coin)) = bot.nearest::<Coin>(&self.world) {
    bot.plan(|bot| bot.go(coin));
}
```

```text
agentengine playtest                                         what is broken, and how often they win
agentengine playtest --compare weapons.toml:dagger/harm=4,6  which of two values is harder
agentengine playtest --values                                which numbers of the tables matter most
```

Three things to do with the answer: play each finding again with the script that it names, bring the beginner above a
half in the first level, and see that a good player still loses sometimes in the last one. Bots do not know what is
fun: for that see `agentengine recipes tune`. `docs/Playtest.md` of the engine has all that a bot can do.

```sh
agentengine run "step 10; expect taken == 0"
agentengine playtest --time 20s
```
