# Looks

Every dragon looks different. It gets its look by chance when it appears, and keeps it while it grows, in saves and on every client. **N** gives you another one, in builds for developers. Later, genes will decide instead of chance.

So far there is one species, the **drake**, with four legs and two wings. A look varies a drake and never makes it something else: fins are kept for a species that swims, and there are no antlers. Wyverns and water dragons will be species with bodies of their own.

## Traits

A look is a list of 146 traits, each a number of its own. **Any mix makes a whole dragon**, because every trait works no matter what the others are.

| About | For example |
|---|---|
| Body | Girth, chest, shoulders, length and thickness of neck and tail, size of paws |
| Head | Length, width and bend of the snout, beak, crown of bone, brow, jaw, size of the eyes |
| Horns and bone | Length, curl, sweep and twist of the horns, a second pair, spines, plates, quills, spikes, a club or thorns on the tail |
| Wings | Length, breadth, deep or smooth edges, tears, and how they fold: as before, tucked, raised or draped |
| Colours | Hue, strength and lightness of 15 areas, from the back to the rim of the iris |
| Patterns | Bars, spots, rings, nets, stripes and speckles, where they are, how sharp their edges are, eyes and bands on the wings, gloss and shimmer |

**Looks are only looks.** Bodies in the simulation all have the same shape, so nobody flies faster, reaches farther or is easier to hit because of a trait. Legs keep their length for that reason: the simulation decides where feet stand.

## Chance

[styles.jsonld](../ontology/data/dragon/styles.jsonld) has 24 groups of styles, such as builds, horns, wings and coats. Each dragon takes one style of every group, sometimes mixed with a second one, and then all its traits move a little. The seed of the world and the number of the dragon decide, so a saved world makes the same dragons again.

`cargo run --release -p tools -- looks <picture> stands 1 2 3 4` draws the looks that chance makes of these numbers, side by side. Other views are `side`, `behind`, `above`, `open`, `head`, `neck` and `young`. `usual+WingLength=1+Bars=0.8` is the look of the model with two traits changed. `tools film` takes `look=5` to show one in motion.

## Genes later

A gene only has to give numbers to traits: one gene can move several, and several can add up in one. Whoever builds genetics replaces `chance::any` with something that turns genes into a `Look`. Drawing, saves and messages stay as they are.

Each trait has a name, a fixed number, a sentence that explains it, and its least, usual and greatest value, all in the [ontology](10-why-an-ontology.md).

## Adding to it

| What | How |
|---|---|
| A style, or how often it comes | Edit [styles.jsonld](../ontology/data/dragon/styles.jsonld) and build, and the game takes it by itself |
| A trait of colour or pattern | Add its name at the **end** of `TraitName` in [looks.ttl](../ontology/schema/dragon/looks.ttl), say what it is and how far it goes at the end of [traits.jsonld](../ontology/data/dragon/traits.jsonld), and use it in `coat.rs` and `coat.wgsl`. Raise `saveVersion`, and the build tells you if you forget it |
| A new shape | Write a function in [looks.py](../art/dragon/build/looks.py) and a trait of the same name. Then run the script and `tools dragon` |
| A new way to fold the wings | Add angles to `FOLDS` in [wings.rs](../crates/rig/src/wings.rs) and a trait for it. A test makes sure that no skin turns inside out |

The place of a trait in the list is its number in saves, so never move one or take one out.

These numbers aren't in the tune panel (F8), because there are hundreds of them. A sheet of `tools looks` shows what they do.

## How it works

`looks` turns a look and an age into a **dress**: 61,000 moved corners, the joints that move with them, and the colours. That takes about 5 ms, on several cores if many dragons appear at once, and is kept for as long as somebody is near. The skin has no painted colours any more. Textures say where each scale is on the body, and the shader paints it with the colours of that dragon.

On 31 December 2026, 128 different dragons cost as much as 128 equal ones did before: 3 ms on an RTX 5090 while they fly. A snapshot of them grew from 68 to 86 kB, because each one holds all looks. An online server should send a look only once.
