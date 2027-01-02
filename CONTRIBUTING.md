# Contributing

You don't have to know the whole game. Pick one [module](docs/6-modules.md), and read its row and its contract.

**Core rule: [no third-party assets](CREDITS.md#the-rule).** Models, textures, sounds, music and animations are made for this project. Free ones from elsewhere are out too, also as placeholders. Only fonts may come from others, with an open licence.

**New models come from Opus 5.6 with Blender, and new sounds from Astra 6.3.** [Style](docs/8-style.md) says how, and what they should look and sound like. If you don't have access to one of them, [ask for the asset on Discord](https://discord.gg/9RkuZuSSH).

Everything here is under the [MIT licence](LICENSE), and so is what you add.

## Set up

1. Install [Rust](https://rustup.rs). The right version comes by itself (`rust-toolchain.toml`). On Linux, also install `pkg-config` and the ALSA development files.
2. Is the project in a synced folder such as OneDrive? Then put the build output somewhere else, because it grows to many gigabytes. Make the file `.cargo/local.toml`, which Git ignores:

   ```toml
   [build]
   target-dir = "D:/dragon-build"
   ```

3. Run `cargo run --release`, and press F1 in the game. The first start downloads the [large assets](#large-assets), about 880 MB. The tests and tools need them too.

To change numbers, keys, systems or rules, also install [uv](https://docs.astral.sh/uv/). It gets the right Python and all else by itself. [AGENTS.md](AGENTS.md) says where each kind of change goes, for people and for coding agents, and has a whole example of a new system.

Only work on the models in `art` needs Blender (5.2). Only the trained reflexes need training.

## Pick work

**Start with [the tracker](STATUS.md#needed-now).** It lists what is needed most, and what is free to take. If nothing there fits you:

- **Something that exists**: improve one module and stay inside its folders.
- **Something new**: take a row from [Not started](docs/6-modules.md#not-started). Design comes first, so begin with an issue, not with code.
- **Making room for others**: take a [split](docs/6-modules.md#where-we-still-collide).
- **A design question**: argue for an answer to one that is [open](docs/7-decisions.md#open).

Put your name in the tracker or say in an issue what you take, above all if it is one of the [files that can't be merged](docs/6-modules.md#files-that-cant-be-merged).

## Make a change

1. One pull request does one thing, in one module if possible.
2. A change to a [contract](docs/6-modules.md#contracts) goes in alone and first.
3. Keep the [rules of the architecture](docs/1-architecture.md#rules). The most important one: the client never changes the world.
4. Numbers that someone may want to tune go into `ontology/data`, not into code. Files that the build generates are never changed by hand.
5. New behaviour in the simulation comes with a test that runs without a window.
6. If you decide something that was open, update [Decisions](docs/7-decisions.md) in the same pull request.
7. New art and sound follow the [style](docs/8-style.md), and [Credits](CREDITS.md#adding-something) says how they were made. A pull request with a third-party asset can't be merged.
8. If it finishes a need or moves a milestone, update [Status](STATUS.md) in the same pull request.

Before you send it:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --release --workspace
```

And after a change in `ontology` or to a system, in the folder `ontology`:

```
uv run dragon-ontology build
uv run pytest
```

GitHub runs the same checks for each pull request, except the tests of `render`, which need a graphics card.

For a change to the picture, add pictures from before and after (`tools shots`) and the times (`tools speed`). For a change to movement, add a film sheet (`tools film`).

## Large assets

Textures, models, the island, sounds, creatures and the art of models aren't in Git, because Git keeps every old version of a file forever. They are packs in the release [`assets`](https://github.com/DragonMMO/DragonMMO/releases/tag/assets), and `assets/packs.ron` says which packs fit this version of the code.

**The game gets them when it starts**, and after a `git pull` only the packs that have changed. If you changed a file in one of them, it leaves that whole pack alone and tells you. `tools fetch` does the same without starting the game, and also brings back files that you deleted.

**To change an asset:**

1. Make it again with its script or tool, or put the new file in its folder.
2. Run `tools pack <folder>`. It makes a new pack of everything that has changed, and writes it into `assets/packs.ron`. With names after the folder, it only makes those.
3. Commit `assets/packs.ron`, together with the script.
4. Put the new packs into a release of your own fork, and link it in the pull request.

Whoever merges it tries the packs with `tools fetch from <folder>`, and adds them to the release `assets` before merging. Old packs stay there, because older versions of the code need them.

**Each creature has its own packs:** `creature-sheep` is what the game loads, and `sheep` is the work on its model, which the game doesn't need. So nobody has to upload all models again for a new animal. `tools pack` finds new ones by their folders in `assets/creatures` and `art`.

`tools fetch dragon` also gets the Blender file, the full textures and the pictures of the dragon, 566 MB. Only work on the model needs them.

## The download for players

GitHub makes `DragonMMO-windows.zip`, with [this list of steps](.github/workflows/download.yml). It holds the game without the large assets, and the licences of all libraries. The game keeps its assets and saves in `%LOCALAPPDATA%\DragonMMO`.

- **To try it:** on GitHub, open *Actions*, *Download for players*, and *Run workflow*. The zip is at the end of the page of that run.
- **To release it:** push a tag such as `v0.1.0`. This makes a draft of a release. Download the zip from the draft, play it, and then publish the draft. After the first one, put this link into the README, which always leads to the newest release that is published: `https://github.com/DragonMMO/DragonMMO/releases/latest/download/DragonMMO-windows.zip`

The packs that `assets/packs.ron` names have to be in the release `assets` first. Otherwise the steps stop, because players couldn't start the game either.

To make the zip on your own PC, run `bash download/make.sh target/download` in Git Bash. A build from your PC has the name of your Windows user in it, so give people the one from GitHub.

## Keys for testing

F1 shows all keys. These help most while you work. All but P, F1 and F2 are only in builds with the feature `developer`, which is on by default:

| Key | What it does |
|---|---|
| Nothing | New numbers count as soon as `dragon-ontology build` has written them. While `dragon-ontology watch` runs, that is each time you save a file in `ontology` |
| F5 | Reads shaders and all numbers again while the game runs. Trees, plants, who lives in which region, and `flight.mind` need a restart |
| F8 | Changes numbers while the game runs, with their ranges and what they mean. Enter exports them, and `dragon-ontology apply ../tuned.json` puts them into the ontology |
| F3 | Numbers: time for each pass, simulation tick, position, speed |
| F4 | Sends messages through memory, as bytes, or as bytes with 0.1 s delay |
| F7 | Switches between key poses and trained reflexes |
| N | Makes your dragon [look](docs/11-looks.md) like another one |
| F2 | Low, Medium, High |
| P | Free camera, to get to any place on the island |
| [ and ], T and G | Age, and hour of the day |
| O and L | Call an opponent, and send it away |

## Tools

Run them with `cargo run --release -p tools -- <command>`.

| Command | What it does |
|---|---|
| `fetch`, `pack <folder> [pack]...` | Get and make the packs of [large assets](#large-assets) |
| `island` | Makes the island again from code, in about 40 seconds |
| `rocks`, `textures` | Make the models of cliffs and boulders, and textures of the ground |
| `flowers` | Makes the models of flowers and tall grass, and their textures |
| `twigs` | Connects loose twigs in the models of trees |
| `portraits` | Takes the pictures that stand in for far trees, in about 2 minutes. Needed after a change to a tree |
| `looks <picture> <view> <look>...` | Draws dragons that [look different](docs/11-looks.md) side by side |
| `dragon`, `creature <name>` | Turn `art/dragon` and the folder of any animal, such as `sheep` or `trout`, into the files that the game reads. The second one also takes the picture for the [bestiary](docs/site/bestiary.html). `creature <name> picture` only does that |
| `herds [folder]` | Checks that all animals find good places to live, and draws a map for each |
| `models` | Lists models and textures, and checks that none is missing |
| `film <folder> <kilograms> <scene>...` | Shows how a dragon moves, in sheets of pictures |
| `shots <folder> <spot>...` | Takes pictures without a window, of any place at any hour |
| `compare <old folder> <new folder>` | Compares pictures of the same name, and says how much changed. Good for work that should change nothing |
| `duels` | Lets opponents fight each other many times, and counts what happens |
| `speed` | Flies around the island and measures each pass. With a number, as if the card were so many times slower. With `across`, flies over all land and shows how much memory it takes |
| `pops [folder]` | Looks for things that pop in on that flight, and takes pictures of the worst places |

`cargo run --release -p sim --example balance -- assets` plays the game without a window and says if hunting, food, drinking, fire, flight and fights are where the ontology wants them. The tools of the ontology itself are in [AGENTS.md](AGENTS.md#commands).

**A build for others** goes without the keys for testing: run `uv run dragon-ontology release` in `ontology`. It builds the program and refuses it if something for developers is in it.

## Training the reflexes

The trained reflexes learned to fly by practice. Whoever changes their body, their muscles or the air in `crates/flight` has to let them practise again:

```
cargo run --release -p trainer -- learn 20
cargo run --release -p trainer -- exam
```

The first line takes 20 minutes on a fast processor and writes `assets/data/flight.mind`. It goes on from `crates/trainer/progress.bin`, so keep that file: without it they start as beginners. The second one prints how well they fly.

The key poses need no training. They are in `ontology/data/dragon/poses.jsonld`, and the five posed dragons at the lookout in `ontology/data/lookout.jsonld`. F8 changes them while the game runs, and `tools shots <folder> lookout` takes a picture of those five.
