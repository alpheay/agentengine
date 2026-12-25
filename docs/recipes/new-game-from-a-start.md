# How do I begin with a whole game and make it my own?

<!-- words: start, starting point, template, sample project, example game, starter kit, new project, from scratch, clone, shooter, platformer, racing, Asset Store template, demo project -->

`agentengine kits start` shows whole games with their pictures: title, levels, enemies, sounds, an end that is won and
one that is lost. Take the one that is nearest to what you want, also when the story and the figures will be others.

```text
agentengine new my-game --start shooter
cd my-game
agentengine run "step 60; shot"
```

Its `AGENTS.md` is the map: where the levels, the foes and the numbers are, and which commands prove that all is well.
Then in this order, with a look at the game after each step:

1. **Play it**: `agentengine critic` plays it and shows it in pictures, `agentengine run` opens nothing and answers.
2. **Its words**: the title, the names and the texts are files in `assets`.
3. **Its levels**: a level is a file too. Copy the first one, change it, and `agentengine do "reload; shot"` shows it.
4. **Its figures and its light**: `agentengine kits character` and `agentengine kits light` have others. After
   `agentengine add character/mage` a scene says `prefab = "mage"` in place of the old one.
5. **Its rules**: `src/state.rs`. `agentengine recipes` has the lines for most of what one adds.
6. **Whether it is still good**: `agentengine test`, `agentengine playtest` and `agentengine critic`.

A start is made of pieces, and `agentengine kits NAME` tells of each piece in which starts it is at work. The other way
round, a small game grows with `agentengine add system/menus` and its like into the same thing. What came with the
start belongs to the game: change it, and `agentengine add` alone brings only what you have left as it was up to date.
