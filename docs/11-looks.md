# Looks

Every dragon looks different. It gets its look by chance when it appears, and keeps it while it grows, in saves and on every client. **N** gives you another one, in builds for developers. Later, genes will decide instead of chance.

So far there is one species, the **drake**, with four legs and two wings. A look varies a drake and never makes it something else: fins are kept for a species that swims, and there are no antlers. Wyverns and water dragons will be species with bodies of their own.

## Traits

A look is a list of 193 traits, each a number of its own. **Any mix makes a whole dragon**, because every trait works no matter what the others are.

| About | For example |
|---|---|
| Body | Girth, chest, hump or hollow back, hips, belly, ribs that show, size of haunches, shanks, toes and paws |
| Neck | Length, thickness, depth, where it is thickest, a hood, a crest, a pouch at the throat |
| Tail | Length, thickness, a bulge, how fast it gets thin, flat or deep |
| Head | Length, width and bend of the snout, height of the skull, beak, notch, underbite, casque, crown of bone, brow, jaw, size of the eyes |
| Posture | How it holds neck, head and tail, how long its legs are, and whether it stands higher in front or behind |
| Horns and bone | Length, curl, sweep and twist of the horns, a second pair, spines, plates, quills, spikes, a collar, feelers, a club, a hook or thorns on the tail |
| Wings | Length, breadth, long or short arms, how far down the body they reach, how far apart the fingers are, deep or smooth edges, hooks, streamers, tears |
| Folded wings | Seven ways to lay them: as the model does, tucked, raised, draped, arched, flat and low. Each can be higher, farther out and more open |
| Colours | Hue, strength and lightness of 15 areas, from the back to the rim of the iris |
| Patterns | Bars, spots, rings, nets, stripes and speckles, where they are, how sharp their edges are, eyes and bands on the wings, gloss and shimmer |

**Looks are only looks.** Bodies in the simulation all have the same shape, so nobody flies faster, reaches farther or is easier to hit because of a trait. So `rig` brings together what is drawn and what is so:

- **Paws** stand where the simulation puts them. Longer legs lift the body, and shorter ones let it down.
- **Mouths** come to where the simulation has them when they bite, eat, drink or breathe fire. At other times a dragon holds its head as it likes.
- **Folded wings and tails** stay above the ground when a dragon stands, also long ones on short legs.

Tests in `crates/rig/src/tests.rs` watch all three with dragons that chance made.

## Chance

[styles.jsonld](../ontology/data/dragon/styles.jsonld) has 29 groups of styles, such as builds, necks, horns, wings and coats. Each dragon takes one style of every group, sometimes mixed with a second one, and then all its traits move a little. The seed of the world and the number of the dragon decide, so a saved world makes the same dragons again.

`cargo run --release -p tools -- looks <picture> stands 1 2 3 4` draws the looks that chance makes of these numbers, side by side. Other views are `side`, `behind`, `above`, `open`, `head`, `face`, `flank`, `neck`, `shoulders` and `young`. `usual+WingLength=1+Bars=0.8` is the look of the model with two traits changed. `tools film` takes `look=5` to show one in motion.

## Nothing comes out where it shouldn't

Any two traits can meet, and nobody can look at all of them. So the code that builds a body keeps it whole:

- **Folded wings** keep their skin in layers that hardly cut through each other. The directions of the arm and the fingers in `FOLDS` were searched by measuring those cuts in many dragons. How far the tips of the fingers reach also counts. Raised and draped wings always stand a little away from strong hind legs. Very broad wings still cut through themselves a bit near the lowest finger.
- **Horns and spines** begin below the skin, wherever traits move it, so nobody can look into one.
- **Teeth** end inside the other jaw, however long they are and however slim it is. Tusks in front of the lips may be as long as they like.
- **Tails** get thinner evenly from the hips to the tip. A shape that does that within a short piece looks like a sack with a thread behind it, so a new one for the tail should spread over at least half of it.
- **The shade on the skin** is baked without horns and spines, because every dragon has others.

Tests in `crates/looks` and `crates/rig` watch the wings, the horns and the teeth with dragons that chance made. A test can't see everything, so look at a few sheets after a change to a shape, also from `behind` and at the `face`.

## Genes later

A gene only has to give numbers to traits: one gene can move several, and several can add up in one. Whoever builds genetics replaces `chance::any` with something that turns genes into a `Look`. Drawing, saves and messages stay as they are.

Each trait has a name, a fixed number, a sentence that explains it, and its least, usual and greatest value, all in the [ontology](10-why-an-ontology.md).

## Adding to it

| What | How |
|---|---|
| A style, or how often it comes | Edit [styles.jsonld](../ontology/data/dragon/styles.jsonld) and build, and the game takes it by itself |
| A trait of colour or pattern | Add its name at the **end** of `TraitName` in [looks.ttl](../ontology/schema/dragon/looks.ttl), say what it is and how far it goes at the end of [traits.jsonld](../ontology/data/dragon/traits.jsonld), and use it in `coat.rs` and `coat.wgsl`. Raise `saveVersion`, and the build tells you if you forget it |
| A new shape | Write a function in [looks.py](../art/dragon/build/looks.py) and a trait of the same name. Then run the script and `tools dragon` |
| A new way to fold the wings | Add directions to `FOLDS` in [wings.rs](../crates/rig/src/wings.rs) and a trait for it. Tests make sure that little skin turns inside out or cuts through other skin |
| A new posture | Add it to `Bearing` in [body.rs](../crates/looks/src/body.rs), and use it in [rig](../crates/rig/src/lib.rs) |

The place of a trait in the list is its number in saves, so never move one or take one out.

These numbers aren't in the tune panel (F8), because there are hundreds of them. A sheet of `tools looks` shows what they do.

## How it works

`looks` turns a look and an age into a **dress**: 66,000 moved corners, the joints that move with them, and the colours. That takes about 8 ms, on several cores if many dragons appear at once, and is kept for as long as somebody is near. The skin has no painted colours any more. Textures say where each scale is on the body, and the shader paints it with the colours of that dragon.

On 1 January 2027, 128 different dragons cost as much as 128 equal ones did before: 3 ms on an RTX 5090 while they fly. A snapshot of them grew from 68 to 92 kB, because each one holds all looks. An online server should send a look only once.
