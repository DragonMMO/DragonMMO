---
name: add-system
description: Add a gameplay system to the DragonMMO simulation, such as cold water, sleep or a new way to move. Use it whenever something new has to happen in each tick, or when state of dragons, sheep, trout or the world has to change in a new way, also if nobody says "system". Not for a number that a system already reads (use add-number), not for what is on a dragon for a while, such as venom or a wound (an entry in ontology/data/effects, see docs/15-effects.md), and not for camera, sound or pictures.
---

# Add a system

Read [AGENTS.md](../../../AGENTS.md) first, above all *Ontology first* and *A whole example*. It is the only description. This only says what is easy to get wrong.

1. **Look whether there is one already.** `CODEMAP.md` lists every system, what each changes, and who changes a piece of state. Often a system only needs another number.
2. **Describe before you write code**, in the order of *Ontology first*: definition and state, limits, data. Raise `saveVersion` if a save holds more.
3. **Let the tool write the beginning.** In `ontology/`:
   `uv run dragon-ontology new system <name> --summary "<one sentence>" --after <system> --reads ... --writes ... --uses ...`
   Never write the entry, the file and `mod.rs` by hand.
4. **Choose its place on purpose.** Each system sees what those before it left in this tick, and what those after it left in the last one. The page *Systems* on the site shows that.
5. **Write what it does** in the new file, until the compiler has no warnings. If it needs something else, change the entry too, and build. They have to say the same.
6. **Test it** in `crates/sim/tests` without a window: that it does what it should, that a save in the middle goes on in the same way, and that nothing else changed (`uv run dragon-ontology replay`).
7. **Run everything** under *Before you send it* in AGENTS.md, and say what you didn't test.

Don't: call another system, ask for more than the entry says, keep state in a `Local`, ask whether a dragon has a player, or put something there that only one player sees. That belongs in the client.
