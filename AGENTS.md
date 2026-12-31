# How to change this game

For people and for coding agents. It says how the code is built, and where each kind of change belongs.
[CODEMAP.md](CODEMAP.md) lists what there is right now, [docs/RULES.md](docs/RULES.md) says what must stay true, and the build keeps both up to date.

## The idea

1. **What the game is made of is written once, in `ontology/`:** every definition with its numbers, what state there is, which system touches it, and the rules.
2. **The build checks all of it and generates code from it.** If anything is wrong, it says what, and writes nothing.
3. **The game never reads the ontology.** It reads the generated `assets/data/*.ron` into generated Rust types.

| Kind | What it is | Where |
|---|---|---|
| Definition | Fixed, the same for everyone. Its numbers are data | `ontology/schema`, `shapes` and `data`, by topic |
| Component, world state | Changes while the game runs. Holds nothing that a definition already says | `ontology/schema/state.ttl` |
| System | One step of a tick. The only thing that changes state | `ontology/data/systems.jsonld` and `crates/sim/src/systems/` |
| Rule | What every change must respect, and what holds it | `ontology/rules.ttl` |

**Server or client?** Systems and state are always on the server, which is `crates/sim`. The client only sends commands and shows snapshots. What each definition and file belongs to is under
[Where it runs](CODEMAP.md#where-it-runs), and the build works that out from the code.

## Commands

You need [uv](https://docs.astral.sh/uv/) besides Rust. Run these in `ontology/`:

| Command | What it does |
|---|---|
| `uv run dragon-ontology build` | Checks everything, tries new Rust in a copy, then writes all generated files |
| `uv run dragon-ontology check` | The same without writing. Fails if a generated file is out of date |
| `uv run dragon-ontology apply ../tuned.json` | Takes over what the tune panel exported |
| `uv run dragon-ontology replay [version]` | Plays recorded scenarios with an older version and with this one, and compares every tick. `before-ontology` is the original game at `c34bd56` |
| `uv run dragon-ontology release` | Builds the game without what developers need, and refuses it if something is left |
| `uv run pytest` | Breaks the ontology in every way that a check knows, and looks if the build says so |

And at the top: `cargo test --release --workspace`, `cargo clippy --workspace --all-targets`, `cargo fmt --all`, and
`cargo run --release -p sim --example balance -- assets`, which plays the game without a window and compares it with the balance targets.

## Where to make a change

| You want to | Do this |
|---|---|
| **Change a number** | Edit it in `ontology/data`, build, and press F5 in the running game. Or press F8 in the game, change it there, Enter to export, then `apply`. If saves, balance or tests change with it, that is the point: look at them |
| **Add a number** | Schema: a property with `rdfs:comment`, `dragon:unit` and `dragon:moreMeans`, and its name in `dragon:fields` of the class. Shape: least and most. Data: the value. Code: read it, as `diet.my_number`, because the build refuses a number that nothing reads. Then build. Two things can't share a name, even in different files |
| **Add an entry**, such as a flock, a tree or a key | Copy one in its data file. New scenery goes to the end, because the island's files know it by its number. The build remembers the numbers in `ontology/tile-numbers.txt` |
| **Add a kind of definition** | A class with `dragon:idPrefix` and `dragon:fields` in the schema, a closed shape, entries, and code that reads them. Say `dragon:onlyForTheClient true` if the simulation doesn't need it, or `dragon:onlyForTools true` if the game never does |
| **Change what is right for the balance** | A `BalanceTarget` in `ontology/data/tools.jsonld`, with the reason. Never only because the game misses it |
| **Add state** | A component or world state in `state.ttl`, and for a component its place in `dragon:has` of the entity. Raise `saveVersion` in `ontology/data/world.jsonld` if a save holds it. Do that by hand too when you change a type inside a save that is written by hand, such as the body: a test compares the length of a save, but can't see everything |
| **Add a system** | An entry in `systems.jsonld` with its order, what it reads, writes and uses, a file in `crates/sim/src/systems/` with `pub(crate) fn run`, and its name in `mod.rs` there. The function asks for exactly what the entry says |
| **Add a key** | An entry in `ontology/data/client/keys.jsonld`. A new action also needs a name in `keys.ttl` and an arm in `main.rs`, or in `developer.rs` if it is only for testing |
| **Add a command or something to see** | `crates/protocol`. It is written by hand, because clients and the simulation share it |
| **Add or change a rule** | `ontology/rules.ttl`, with what holds it: a shape with `dragon:enforces`, a check with `@enforces`, or a test in `dragon:heldIn`. A shape or a check also needs a case in `ontology/tests/test_build.py` that breaks it |
| **Change how fire, flight or a body works** | The code in `crates`, as before. Formulas are code, and what one may want to tune is data |

## Conventions

- **Never edit a generated file.** `dragon-ontology check` finds it if you do. Change the ontology or the generator in `ontology/dragon_ontology`, and build.
- **Systems never call each other.** They read what others left, in the order of the tick. Shared maths goes into a plain function outside `systems/`.
- **A system says all that it touches.** Types that would hide it, such as `Commands`, `Local` or `EntityMut`, are refused by clippy. Use `Spawner` and `Remover` from `births.rs`.
- **No loose numbers in converted code.** 0, 0.5, 1 and 2 are fine. Any other number with a fraction that stays in the code says why: `// fixed: why`, on the line, above a statement, or above a function. The list of converted files is `CONVERTED` in `code.py`.
- **Everything that is declared is used.** What is for later says so in `keptFor` or `planned`.
- **The simulation knows no window, no player and no luck of its own.** The same commands give the same world.
- **A number may ruin the game, but never stop it.** The tune panel lets anyone go to the end of a range, and a test tries that with every number.
- **Tools for developers stay in `crates/client/src/developer.rs` and its folder**, behind the feature `developer`. It is on by default. Builds for others use `--no-default-features`.
- **Old data has no second way in.** A format that changes gets a new version, and the old one is refused with a clear message.
- **Plain words** in names, comments and messages, like in the rest of the docs. A comment says why.

## What stays in code on purpose

The body in `flight` (`anatomy`, `grasp`, `legs`, `air`, `pilot`) and the trained reflexes: the trainer uses them without data files, and other numbers would mean training again. Also shaders, the generators in `crates/tools`, and messages.

## Before you send it

```
cd ontology
uv run ruff check
uv run ruff format --check
uv run dragon-ontology check
uv run pytest
cd ..
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --release --workspace
cargo run --release -p sim --example balance -- assets
```

If a change isn't meant to be felt, `uv run dragon-ontology replay main` in `ontology` shows it for the simulation. After a change to a formula or a range, also
run `cargo test --release -p client no_two -- --ignored`. It tries all pairs of numbers at the ends of their ranges, which takes about ten minutes.
Say what you didn't test. The tests don't look at the picture, and nobody but you plays it.
