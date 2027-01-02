# Creatures

**A new animal is one data file and one model.** Nobody writes Rust for it, unless it moves or behaves in a way that no other animal does. That is what it takes to have hundreds of them, and still see quickly what lives where, how it behaves and what it is worth. The [bestiary](site/bestiary.html) shows all there are, and what each one lacks.

## Five layers

| Layer | What it is | Written as | There are |
|---|---|---|---|
| **Body plan** | Names of the bones, gaits, how it hangs in a paw and goes down a throat | Rust, in `crates/rig` | Hoofed, fish |
| **Behaviour** | One thing that animals do: move, graze, watch, fear dragons, stay together | Rust, in `crates/sim/src/systems` | 5 |
| **Temperament** | How an animal lives: the numbers of its behaviours | [temperaments.jsonld](../ontology/data/temperaments.jsonld) | A skittish herd |
| **Creature** | Model, forms, sizes, weights, habitat, how large its herds are, voice, symbol | A file in [creatures](../ontology/data/creatures) | Sheep, deer, trout |
| **Region** | A part of the map, and how dense the herds of each creature are there | [regions.jsonld](../ontology/data/regions.jsonld) | 8 |

New animals mostly add to the last three. The first two grow slowly, and then all animals can use what is new.

## Add one

Say it is a boar, with hooves like the others.

1. **The model** goes to `art/boar`, with a recipe `model.json` beside it: which file is the male, the female and the young one, and how many triangles to keep for greater distances. [The sheep](../art/sheep/README.md) are an example to copy. The bones have the same names as theirs, or the recipe says which is which.
2. **The data** is a copy of `ontology/data/creatures/sheep.jsonld`, as `boar.jsonld`. It names a temperament and a habitat, and new ones of those are entries in their files. The voice can be borrowed from another animal at first, with another pitch.
   - **What eating it does** is optional: `eaterGets` names one or more [effects](15-effects.md), such as strength that comes back faster after venison.
3. **Where it lives:** a line in one or more regions, with a density, such as `0.1`.
4. `uv run dragon-ontology build` in `ontology`. It gives the boar its number and says what is wrong.
5. `cargo run --release -p tools -- creature boar` makes the files for the game and the picture for the bestiary. `tools herds` checks that its herds find good places, and draws a map.
6. Build again, for the bestiary, and play.

Each creature has [packs of its own](../CONTRIBUTING.md), so nobody uploads the models of all others again. Two people who add animals meet only in the list of regions, and in two lists that the build writes.

**What the build refuses:** a creature with a habitat or a temperament that there isn't, one that walks faster than it runs, a herd that could be without animals, young that could be without a female to follow, a region that goes beyond the map or is too small for a herd, and any code of the game that names a creature. The last one keeps all of this clean.

**A fish** is an entry of its own kind, because it has no forms, no gaits and nothing to graze. [trout.jsonld](../ontology/data/creatures/trout.jsonld) says how it swims and what water it likes, and its shoals live in regions too. Everything else is the same: recipe, commands, numbers, packs and bestiary. The names of its bones are in [the rig](../crates/rig/src/fish.rs).

**Numbers never change.** Saves and messages know an animal by a number. The build gives a new one the next number, and keeps them in `ontology/creature-numbers.txt`.

## Behaviour

A temperament has five parts, one for each behaviour: `moves`, `grazes`, `watches`, `fears` and `herds`. Creatures share it, so a change is made once. An animal that should feel different gets one of its own, which costs nothing but thought.

- **What wins is the same for all:** burning grass, then a dragon, then the fright of others, then habit. So nobody has to set priorities, and players learn to read animals.
- **No scripts and no behaviour trees for single animals.** Each would be a small program that somebody has to test. If an animal needs something special, that becomes a behaviour that others can have too.
- **The tune panel shows temperaments, not creatures**, because hundreds of animals would add thousands of numbers. Creatures are changed in their file while `dragon-ontology watch` runs.

## Maps

Whoever designs a map thinks in regions: "many deer in these woods, and a few sheep on that meadow".

- **A region** is one or more circles on the map, and a **density** for each creature that lives there. Nobody counts herds.
- **Density goes from 0 to 1**, and the bestiary shows it as 0 to 100%. It says how full the region is, counting only ground or water that suits the creature. At 0 none live there, and at 1 no more herds would fit side by side. So the same density gives a larger region more herds, and mountains in it change nothing.
- **How large a herd is** belongs to the creature, from the fewest to the most of each form. So does how far it roams.
- **A habitat** says what ground a creature likes: how steep, how high, and how many trees on average. It is always dry land. A fish has the same for water: how deep, how fast, and how wide.
- **Luck does the rest.** When a world begins, it decides how many herds and shoals there are, how large each one is, and where it lives: where the ground or the water fits, and no other one is. Where the density gives less than one herd, a world may have none. Different creatures share the land of a region, and take turns in choosing it. In place of a herd that was eaten up, another one begins elsewhere, away from dragons.
- **`tools herds <folder>`** draws a map for each creature: green where it could live, circles for its regions, and dots where its herds begin in 50 worlds. It also says how many herds that gives. It fails if one never lives in a region that lists it, or has hardly any room there.

Nobody types in places or counts any more.

## Bestiary

[The page](site/bestiary.html) is for whoever designs the game. The build writes it from the data, and `tools creature` makes its pictures, which are small enough for Git.

- Every creature with its picture, forms, weights and speed, how much it fills dragons of several ages, and who can chase it on foot.
- What ground it likes, in which regions it lives, and how dense it is there. There are no numbers of the whole world, because they are luck.
- **What is missing:** forms, a voice, simpler shapes, a symbol.
- **A table of regions** and what each has, and how dense it is: small, normal and large meals, and prey that one only gets from the air. An empty field is a gap in the map.

## Many animals

Measured on 2 January 2027 on a desktop PC, with 16 dragons and the herds many times over:

| Animals | A tick of the server, which may take 16 ms |
|---|---|
| 101 | 0.3 ms |
| 1,010 | 0.5 ms |
| 2,525 | 0.7 ms |
| 5,050 | 1.5 ms. Before, it was 24 ms |
| 10,100 | 2.6 ms |

`cargo run --release -p sim --example many -- assets` measures it again. It is fast because each herd only looks at its own animals, and all walk at the same time on several threads. So nobody has to fall asleep when no dragon is near.

- **The number of different creatures costs almost nothing.** The game reads a model when such an animal comes near, and lets go of it half a minute after the last one is out of sight. Each creature is about 9 MB to download.
- **Voices are all read at the start**, about 1 MB each. With hundreds of them, they have to wait until they are needed too.
- **Messages are not ready for the network.** Each one holds every animal, and 5,000 of them are 276 kB, 60 times a second. That is fine as long as client and server are one program. Before there is a real server, each player may only get what is near.

## What is open

| Question | What it holds up |
|---|---|
| What does an animal give besides food, and can it do something to a dragon? [Abilities](13-abilities.md) is a plan for both | Rewards, and creatures that do special things |
| How large may prey be? Nothing limits that, so a dragon would swallow a bull whole | Large animals |
| Should players have a bestiary of their own, that fills in with what they saw, caught or ate? The text and the pictures are there, but it needs a menu and a memory in the save | A book for players |

Also not built: birds, catching fish, and animals of one kind that look different from one another. Dragons have [traits](11-looks.md) for that.

**Art is the slow part.** Code for hundreds of animals doesn't make hundreds of models. What helps is few body plans with the same bones, so that motion, import and checks are there already. A new model can begin as a change of shape of one that exists.
