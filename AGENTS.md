# How to change this game

For people and for coding agents. It says how the code is built, and where each kind of change belongs.
[CODEMAP.md](CODEMAP.md) lists what there is right now, [docs/RULES.md](docs/RULES.md) says what must stay true, and the build keeps both up to date.

## The idea

1. **What the game is made of is written once, in `ontology/`:** every definition with its numbers, what state there is, which system touches it, and the rules.
2. **The build checks all of it and generates code from it.** If anything is wrong, it says what, and writes nothing.
3. **The game never reads the ontology.** It reads the generated `assets/data/*.ron` into generated Rust types.

[Why an ontology](docs/10-why-an-ontology.md) says what this is good for, what it costs, and when not to use it.

| Kind | What it is | Where |
|---|---|---|
| Definition | Fixed, the same for everyone. Its numbers are data | `ontology/schema`, `shapes` and `data`, by topic |
| Component, world state | Changes while the game runs. Holds nothing that a definition already says | `ontology/schema/state.ttl` |
| System | One step of a tick. The only thing that changes state | `ontology/data/systems.jsonld` and `crates/sim/src/systems/` |
| Rule | What every change must respect, and what holds it | `ontology/rules.ttl` |

**Server or client?** Systems and state are always on the server, which is `crates/sim`. The client only sends commands and shows snapshots. What each definition and file belongs to is under
[Where it runs](CODEMAP.md#where-it-runs), and the build works that out from the code.

## Ontology first

Whatever is new begins in `ontology/` and ends in Rust, in this order. The build tells you what is missing.

1. **Look first.** [CODEMAP.md](CODEMAP.md) and the [site](docs/site/index.html) know every number, state and system. It may be there already, or be one number away.
2. **Say what it is**, in `ontology/schema`: a definition with its numbers, and state if something has to be remembered from tick to tick.
3. **Say what is allowed**, in `ontology/shapes`: the least and the most of each number, and rules between them.
4. **Give it values**, in `ontology/data`.
5. **Begin its system** with `uv run dragon-ontology new system`. That writes the entry, the file in Rust and the line in `mod.rs`, and builds. Now the types exist, and the function asks for exactly what the entry says.
6. **Write what it does**, in Rust, until the compiler has no warnings.
7. **Build** again, with `uv run dragon-ontology build`. Then test it, and run all of [Before you send it](#before-you-send-it).

If a system that is there already reads the new number, leave out step 5: write the code that reads it, and build. The build refuses a number that nothing reads.

Code that comes first gets its numbers from nowhere, and the build refuses it. [A whole example](#a-whole-example) goes through all of it once.

## Commands

You need [uv](https://docs.astral.sh/uv/) besides Rust. Run these in `ontology/`:

| Command | What it does |
|---|---|
| `uv run dragon-ontology build` | Checks everything, tries new Rust in a copy, then writes all generated files |
| `uv run dragon-ontology check` | The same without writing. Fails if a generated file is out of date |
| `uv run dragon-ontology apply ../tuned.json` | Takes over what the tune panel exported |
| `uv run dragon-ontology watch` | Checks each time that you save a file, and gives new numbers to the running game. If something is wrong, it says what, and the game keeps the old ones |
| `uv run dragon-ontology new system <name> ...` | Begins a system: its entry, its file in Rust and its name in `mod.rs`. `--help` lists what it wants to know |
| `uv run dragon-ontology replay [version]` | Plays recorded scenarios with an older version and with this one, and compares every tick. Without a version, the older one is `main` |
| `uv run dragon-ontology release` | Builds the game without what developers need, and refuses it if something is left |
| `uv run pytest` | Breaks the ontology in every way that a check knows, and looks if the build says so |

And at the top: `cargo test --release --workspace`, `cargo clippy --workspace --all-targets`, `cargo fmt --all`, and
`cargo run --release -p sim --example balance -- assets`, which plays the game without a window and compares it with the balance targets.

## Where to make a change

| You want to | Do this |
|---|---|
| **Change a number** | Edit it in `ontology/data` while `dragon-ontology watch` runs, and the running game has it a moment after you save. Or build, and the game takes it by itself. Or press F8 in the game, change it there, Enter to export, then `apply`. If saves, balance or tests change with it, that is the point: look at them |
| **Add a number** | Schema: a property with `rdfs:comment`, `dragon:unit` and `dragon:moreMeans`, and its name in `dragon:fields` of the class. Shape: least and most. Data: the value. Code: read it, as `diet.my_number`, because the build refuses a number that nothing reads. Then build. Two things can't share a name, even in different files |
| **Add an entry**, such as a region, a tree or a key | Copy one in its data file. New scenery goes to the end, because the island's files know it by its number. The build remembers the numbers in `ontology/tile-numbers.txt` |
| **Add a creature** | A file in `ontology/data/creatures`, its model in `art/<name>`, and a line in a region that it lives in. No Rust. [Creatures](docs/12-creatures.md) goes through it |
| **Add an effect**, such as venom, a wound or a good meal | An entry and its look in `ontology/data/effects`, and its name in whatever gives it. No Rust, unless it needs a new piece. [Effects](docs/15-effects.md) goes through it |
| **Add a kind of definition** | A class with `dragon:idPrefix` and `dragon:fields` in the schema, a closed shape, entries, and code that reads them. Say `dragon:onlyForTheClient true` if the simulation doesn't need it, or `dragon:onlyForTools true` if the game never does |
| **Change what is right for the balance** | A `BalanceTarget` in `ontology/data/tools.jsonld`, with the reason. Never only because the game misses it |
| **Add state** | A component or world state in `state.ttl`, and for a component its place in `dragon:has` of the entity. Raise `saveVersion` in `ontology/data/world.jsonld` if a save holds it. Do that by hand too when you change a type inside a save that is written by hand, such as the body: a test compares the length of a save, but can't see everything |
| **Add a system** | `uv run dragon-ontology new system`, see [a whole example](#a-whole-example). The function asks for exactly what the entry in `systems.jsonld` says. If one changes, change the other |
| **Let others know that a dragon did something** | A name in `DeedName` in `ontology/schema/deeds.ttl`, its entry in `ontology/data/deeds.jsonld`, and where it shows, in `crates/sim/src/deeds.rs`. Whoever wants to know it reads the state `Deeds`. Nobody keeps a list of their own |
| **Add a key** | An entry in `ontology/data/client/keys.jsonld`. A new action also needs a name in `keys.ttl` and an arm in `main.rs`, or in `developer.rs` if it is only for testing |
| **Add a command or something to see** | `crates/protocol`. It is written by hand, because clients and the simulation share it |
| **Add or change a rule** | `ontology/rules.ttl`, with what holds it: a shape with `dragon:enforces`, a check with `@enforces`, or a test in `dragon:heldIn`. A shape or a check also needs a case in `ontology/tests/test_build.py` that breaks it |
| **Change how fire, flight or a body works** | The code in `crates`, as before. Formulas are code, and what one may want to tune is data |

## A whole example

Swimming should make dragons hungry sooner. How much is a number, and something has to happen in each tick, so this needs a definition and a system. No new state: `Needs` knows already how full a dragon is.

**1. What it is.** `ontology/schema/dragon/chill.ttl`:

```turtle
@prefix dragon: <https://github.com/DragonMMO/DragonMMO/ontology#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .

# What cold water does to a dragon.

dragon:Chill a owl:Class ;
    rdfs:subClassOf dragon:Definition ;
    dragon:idPrefix "TheChill" ;
    dragon:single true ;
    dragon:fields ( dragon:chillMinutes ) ;
    rdfs:comment "What cold water does to a dragon." .

dragon:chillMinutes a owl:DatatypeProperty ;
    rdfs:domain dragon:Chill ;
    rdfs:range xsd:double ;
    dragon:unit dragon:Minutes ; dragon:moreMeans "swimming makes hungry later" ;
    rdfs:comment "How long a dragon swims until the cold alone has emptied a full belly." .
```

**2. What is allowed.** `ontology/shapes/dragon/chill.ttl`:

```turtle
@prefix dragon: <https://github.com/DragonMMO/DragonMMO/ontology#> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .

dragon:ChillShape a sh:NodeShape ;
    sh:targetClass dragon:Chill ;
    sh:closed true ;
    sh:ignoredProperties ( rdf:type ) ;
    sh:property dragon:SummaryField , dragon:KeptForField ;
    sh:property [ sh:path dragon:chillMinutes ; sh:datatype xsd:double ; sh:minInclusive 0.1 ; sh:maxInclusive 600.0 ; sh:minCount 1 ; sh:maxCount 1 ] .
```

**3. Its values.** `ontology/data/dragon/chill.jsonld`:

```json
{
  "@context": "../../context.jsonld",
  "@graph": [
    {
      "@id": "dragon:TheChill", "@type": "dragon:Chill",
      "summary": "A short swim costs little, and nobody lives in the lake.",
      "chillMinutes": 20.0
    }
  ]
}
```

**4. Its system.** In `ontology/`. It also builds, and says that nothing reads `Chill.chillMinutes` yet:

```
uv run dragon-ontology new system chill --summary "Swimming makes dragons hungry sooner." --after live --reads Body --writes Needs --uses Chill
```

It comes after `live`, so both take from the belly before anyone asks how strong a hungry dragon is. `Needs` has more than one writer, and says in `ontology/schema/state.ttl` why. Now there is one more reason, so that sentence changes too.

**5. What it does.** The command made `crates/sim/src/systems/chill.rs` with everything but the inside of the loop:

```rust
//! Swimming makes dragons hungry sooner.

use bevy_ecs::prelude::*;
use defs::Chill;
use dragon_core::TICK;
use flight::Mode;

use crate::body::Body;
use crate::components::Needs;

pub(crate) fn run(chill: Res<Chill>, mut all: Query<(&Body, &mut Needs)>) {
    for (body, mut needs) in &mut all {
        if body.dragon.mode == Mode::Water {
            // fixed: seconds in a minute
            needs.fed = (needs.fed - TICK as f32 / (60.0 * chill.chill_minutes)).max(0.0);
        }
    }
}
```

**6. That it works.** Build again. Then a test in `crates/sim/tests` lets one dragon swim and another one stand, and compares how full they are. `uv run dragon-ontology replay` shows that only scenarios with swimming dragons changed, and the balance runs show whether anyone goes hungry now. The code map, the site, the tune panel and saves know about it without any more work.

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

If a change isn't meant to be felt, `uv run dragon-ontology replay` in `ontology` shows it for the simulation. After a change to a formula or a range, also
run `cargo test --release -p client no_two -- --ignored`. It tries all pairs of numbers at the ends of their ranges, which takes about ten minutes.
Say what you didn't test. The tests don't look at the picture, and nobody but you plays it.
