---
name: add-number
description: Change, tune or add a number of DragonMMO, such as damage, speed, hunger, a delay, a distance, the camera or the sound mix. Use it for "make X faster, stronger, longer or rarer", for balancing, and before any constant with a fraction goes into Rust code. Not for a new step of the simulation (use add-system).
---

# Change or add a number

Read [AGENTS.md](../../../AGENTS.md) first, above all *Ontology first* and *Where to make a change*. It is the only description. This only says what is easy to get wrong.

**First look whether the number is there.** Search `ontology/schema` or the [site](https://hmatt1.github.io/DragonMMO/) for what it does, and not only for its name. `moreMeans` says what happens with more of it.

**To change one:** edit its value in `ontology/data`. Never edit `assets/data`. With `uv run dragon-ontology watch` in `ontology/`, the running game takes it as soon as you save.

- If the build refuses it, the message names the limit or the rule. Limits and rules have reasons: change one only if the reason is gone, and say so.
- Run the balance runs after a change to hunting, food, fire, flight or fights. If a target is missed, tell the person. Never move a target only to make it pass.

**To add one:** meaning, limits, value, and the code that reads it, in this order. Then build, which makes its type. It refuses a number that nothing reads.

- Its unit is the one that the code uses. `Sizes`, `Paces` and `Speeds` are for what should fit every age.
- `moreMeans` says what a player notices, not "a larger value".
- Limits are what the code survives, and not what is good. A test goes to both ends of each.
- If two numbers have to fit together, add a rule to the shape, and a case that breaks it to `ontology/tests/test_build.py`.
- If it can't be tuned in a useful way, it isn't one for the ontology. Leave it in the code with `// fixed: why`.
