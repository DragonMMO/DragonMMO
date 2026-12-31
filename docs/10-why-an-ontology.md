# Why an ontology

An ontology here is one place that says what the game is made of: which definitions there are, what each number means and how far it can go, what state changes, which system changes it, and which rules hold. [Architecture](1-architecture.md#the-ontology) says how it works, and [How to change this game](../AGENTS.md) how to use it. This page says why it is there, what it costs, and when to stay away from it.

## What it is for

Many people and many coding agents are meant to change this game at the same time. Each of them knows a small part of it. So the questions that cost the most time are always the same: *Is there a number for this already? What happens if I raise it? Who else changes this? What must I not break?* A program can answer all of them, if the answers are written down in a form that a program can read.

## What happened without it

All of this is from this repository, and most of it was found while the numbers moved into the ontology:

| What happened | Why nobody noticed | What stops it now |
|---|---|---|
| The delay before a dragon eats by itself was in the code twice, as 0.55 s and as 0.5 s. Whoever let go of the key in between never saw how to eat or drop the sheep | Both numbers were right where they stood | One number, and both read it |
| The docs said that an adult is full after three sheep, and in play it took five. Flocks have lambs too | Nobody counts while playing | [Balance runs](../CONTRIBUTING.md#tools) play the game and compare it with targets |
| The speed of an opponent in a turn could be set so high that the game stopped | Nobody had tried that number | Every number has a least and a most, and a test goes to both ends of each |
| Whoever changed what a save holds had to remember to raise its version | The game loads a wrong save without a word, or fails later | The build compares what a save holds with the last one |
| To learn who changes the hunger of a dragon, one had to read all of the simulation | The code only says it to the compiler | Each system says it, and a test compares that with the compiled code |

## Why not something simpler

Plain data files with Rust types are simpler, and the game had them. They catch a misspelled name. They don't know that toasted meat has to be worth more than raw meat, that a number is in body lengths, which system uses it, or that a key is taken. One can write a check for each of these by hand. Then the meaning is in the checks, and again in the comments, the docs and the panel that changes numbers, and these drift apart.

With one description, the rest follows from it: the Rust types, the checks, the ranges and the help of the F8 panel, the [code map](../CODEMAP.md), the [rules](RULES.md) and the [site](https://hmatt1.github.io/DragonMMO/).

The formats are standards, OWL for the words, SHACL for the limits and JSON-LD for the content. Nobody has to learn all of them: a new entry looks like the one above it. They are there because other tools can read them, and because we didn't have to invent a language of our own.

## What it costs

- **A new number is written in four places:** what it means, its limits, its value, and the code that uses it. In a plain file it would be two. `dragon-ontology new system` and `watch` take some of that work away.
- **One more tool**, uv with Python, for whoever changes numbers, keys, systems or rules. Playing and changing other code needs only Rust.
- **About 3,400 lines of Python** that somebody has to keep alive, and a few minutes more of checks for each pull request.
- **It can be wrong as well.** It knows that a number has a unit, and not that the unit is the right one. Reviews found several descriptions that didn't fit the code.
- **It slows down the first try of something new.** See below.

**Leaving it again would be easy.** The game never reads the ontology. It gets plain Rust and text files, and those would simply become files that people edit.

## When not to use it

- **Formulas and algorithms.** How a wing pushes or how fire curls is code. Only what somebody may want to tune about it is a number for the ontology.
- **What follows from something else**, such as the length of the neck of the model, or 60 seconds in a minute. It stays in the code and says why: `// fixed: why`.
- **Shaders, models, textures and sounds**, and the programs that make them.
- **A first try.** Write the constant into the code and play with it. Files that aren't in the list `CONVERTED` in `code.py` accept that. When you keep it, move it.
- **What only one place will ever read, and nobody will ever change.** If "more of it means ..." has no useful end, it is no number to tune.
