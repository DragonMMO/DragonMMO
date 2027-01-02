# Credits and origins

Everything in this repository, code, art and sound, is under the [MIT licence](LICENSE), except the [font](#the-font). It is our own work, most of it made with AI tools.

## The rule

**No third-party assets, except fonts.** Every model, texture, sound, piece of music and animation is made for this project, by hand, by our code, or with AI tools. For new models and sounds, [Style](docs/8-style.md) says which tools.

- A free licence makes no difference. CC0, CC BY, asset stores, scans and sample libraries are all out.
- A converted, edited or traced copy of someone else's asset is still a third-party asset.
- It counts for placeholders too, and for assets that hide inside a library.
- Fonts by others are allowed if their licence lets everyone use them, change them and ship them with a game, also a paid one. The SIL Open Font License does. The licence text goes next to the font.
- Code libraries are allowed, see [below](#libraries).

## Where the assets come from

| Asset | Origin | How to make it again |
|---|---|---|
| Dragon: models, skeleton, textures | Scripts in `art/dragon/build` | [Dragon model](art/dragon/README.md) |
| Sheep: models, skeleton, textures | Scripts in `art/sheep/build` | [Sheep model](art/sheep/README.md) |
| Goats: models, skeleton, textures | Scripts in `art/goat/build` | [Goat model](art/goat/README.md) |
| Trout: model, skeleton, textures | Made for this project by a contributor with AI tools: a concept picture from ChatGPT, mesh and first skeleton from Meshy (paid plan), made lighter with ChatGPT and Blender. Not made by scripts like the other models | [Trout model](art/trout/README.md) |
| Deer: model, skeleton, textures | Made for this project by a contributor with AI tools: the idea with ChatGPT, mesh, textures and skeleton from Meshy (paid plan), simpler levels with ChatGPT and Blender. Not made by scripts like the other models | [Deer model](art/deer/README.md) |
| Symbols on the screen | Outlines from a script, `art/symbols/make.py` | `python art/symbols/make.py` |
| Island: land, water, places of trees and rocks | Code in `crates/tools/src/island` | `tools island` |
| Cliffs, boulders, rubble | Code in `crates/tools/src/rocks.rs` | `tools rocks` |
| Ground textures | Code in `crates/tools/src/textures.rs` | `tools textures` |
| Flowers and tall grass | Code in `crates/tools/src/flowers.rs` | `tools flowers` |
| Trees, bark, granite, ferns, grass, reeds and other small plants | Our own code. It draws every shape and texture and reads no outside files | The generator isn't in this repository yet |
| Pictures of far trees | Taken from the tree models | `tools portraits` |
| Sounds | Generated with OpenAI Sound, then edited. No recordings by others | [Sound](docs/5-sound.md) |
| Sheep, trout and fire breath | OpenAI Sound, edited with Python and FFmpeg | [Prompts and edits](art/sounds/README.md) |
| Dragon bites and swallows while eating | OpenAI Sound, edited with Python and FFmpeg | [Prompts](art/sounds/README.md#mealwav-10-s) and [edits](art/sounds/meal.py) |
| Ember & Sky hotbar | Original paintings made for DragonMMO with OpenAI image generation | [Ability sheet and prompt](art/symbols/abilities.md) |
| Trained reflexes (`flight.mind`) | Trained here | [Contributing](CONTRIBUTING.md#training-the-reflexes) |

## The font

Text on the screen uses **Rubik**, copyright 2015 The Rubik Project Authors ([source](https://github.com/googlefonts/rubik)), under the [SIL Open Font License 1.1](assets/fonts/Rubik-OFL.txt). It has Latin, Cyrillic and Hebrew letters in every weight from light to black.

## Libraries

The game uses Rust libraries by others, which Cargo downloads. They aren't part of this repository and keep their own licences: MIT, Apache 2.0, Zlib, BSD, ISC and similar ones that fit with MIT. `Cargo.lock` lists them all. The build of the ontology uses Python libraries, which uv downloads and `ontology/uv.lock` lists. They aren't in the game.

Whoever gives out a finished build has to include their licence texts. `download/make.sh` collects them for [the download](CONTRIBUTING.md#the-download-for-players), and stops at a licence that isn't in `download/about.toml`.

## Adding something

Add a row above for every new kind of asset, in the same pull request. Say how you made it: with which script, and with which AI tool. If there is a script, it belongs in this repository, so that others can make the asset again and change it.

If you can't say where something comes from, it can't go in.
