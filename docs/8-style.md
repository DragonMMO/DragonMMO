# Style

**A wildlife film with dragons in it.** Everything looks and sounds as if it lived on this island and somebody had filmed it there. Many people make assets, so this page says what they have in common.

| Settled | |
|---|---|
| Look | Realistic. Invented creatures too |
| Speed | Full detail near the eye, something cheaper that looks the same far away |
| UI | [Clean and out of the way](#ui) |
| Models | Made by [Opus 5.6, with Python scripts for Blender](#models) |
| Sounds | Made by [Astra 6.3](#sounds) |
| No access to one of them? | Ask on Discord, and somebody makes it for you |

## The look

| Do | Don't |
|---|---|
| Start from real animals, plants and stone, and look up how they are built | Cartoon proportions, thick outlines, flat colours, low-poly as a style |
| Give each thing a clear outline that one recognises from far away | Rely on small detail to tell two things apart |
| Show age and use: worn edges, scars, dirt where it would gather | Spotless surfaces, or damage spread evenly over everything |
| Break up symmetry and repetition | Copies that one can spot side by side |
| Let it fit into the landscape | Glow, sparkle and signal colours that only say "look here" |

If realism and beauty pull apart, stay believable first, then choose the more beautiful of the believable versions.

## Shape and size

- **Real size, in metres.** The game compares everything with everything else.
- **Bodies that could work.** Each limb has joints, muscles that move it, and enough bone for its weight. That goes for wings and tails as well.
- **The young aren't small adults.** They have larger heads and eyes, shorter snouts and rounder shapes. Age makes a body longer, harder and more worn.
- **Weight shows.** Large bodies stand wide and move slowly. Poses are balanced, and feet touch the ground.

## Colour and material

- **Colours come from nature** and are slightly muted. Strong colour is for small areas, and has a reason, such as a flower, an eye or a warning.
- **Compare with the neighbours.** Put a new thing next to what is already there. It shouldn't be the brightest or the most colourful thing in the picture by accident.
- **Large, medium and fine.** Colour changes over the whole body, in patches, and from hair to hair or grain to grain. If one of the three is missing, it looks like plastic.
- **No light in the colour texture.** No painted shadows or highlights, because the sun moves. Dark folds go into the occlusion map.
- **No pure black or white**, and nothing natural is metal.
- **Roughness tells materials apart.** As a start: horn and claws 0.4 to 0.5, skin and hide 0.5 to 0.7, fur and wool 0.8 to 0.95. Only wet things shine.

## Motion

Everything that moves is smooth and lively, never robotic. These techniques get us there:

- **Prefer computed motion to clips.** It follows what a thing is doing right now, so it doesn't loop and can change at any moment. Where a clip is the better choice, blend it in and out.
- **The path first, then the pose.** Weight, speed and strength move the body. The pose follows from that.
- **Blend a few key poses** by numbers that change smoothly, such as speed or effort. Don't switch between states.
- **Put springs on the joints.** They keep their speed when the aim changes. A damping of 1 settles without swinging, for bodies. About 0.5 swings on, for loose ends.
- **Pass movement along.** One part leads, and each part after it is a little later or softer.
- **Size sets the clock.** Four times as long takes twice the time.
- **Run cycles on a phase** that grows by speed × time step. Clock × speed jumps when the speed changes.
- **Build in variation.** Cycles differ by a few percent, neighbours are out of step, and bodies at rest sway in slow waves that don't line up.
- **Solve contact last.** A standing foot stays fixed in the world, and the leg reaches for it.
- **Don't depend on the frame rate.** Simulate in fixed steps and blend the picture between them.
- **Move large numbers in the shader,** such as grass and leaves, and write their [motion vectors](3-rendering.md#how-it-works).

Numbers to tune go into the [ontology](1-architecture.md#the-ontology), and F8 changes them while the game runs. Good examples are `soar.rs` and `legs.rs` in `crates/flight/src`, `swing` in `nature.wgsl`, and `eye.rs` for the camera.

## UI

**Clean and out of the way.** People come to see the island, so most of the time there is almost nothing in front of it.

- **The world tells it first.** If a pose, a sound or the light can say it, leave out the bar or the number. So there is no compass, and no display of speed or height.
- **Show it when it matters, then let it go.** Things fade in and out within a second or two.
- **Ember & Sky** stays at the bottom while the player controls the dragon. It has eight slots, four on each half. Bite, fire breath, dodge, roar, fireball and claws each have a painting. Two slots are still empty. A slot is 60 pixels wide. Each slot always shows its key at full brightness, even when empty. A slot is dim if its ability can't work now, fills up while it rests, and has an amber edge if it is worth it right here. Above them, shared fire charge fills an orange bar and stamina fills a green one. Food and water sit on either side as dials without numbers. The free camera hides the whole row.
- **A fireball fills its slot** while it is charged, and the slot gets an amber edge when it is full. After the throw it fills up again until the next one can begin.
- **No crosshair, but for a fireball.** Only while one is charged, an open ring shows where it will burst, dots show its way there, and a small circle shows where to aim at somebody who moves. Ring and circle turn amber when it will hit. After the throw all of that is gone.
- **Keep the middle free.** Contextual hints appear above the hotbar for a few seconds. A place name may be large, for a few seconds.
- **What belongs to a thing is at that thing.** A flock of sheep or a herd of deer has a small symbol above it in the world. When the dragon is close enough and the player looks at a sheep, the symbol goes there and turns into the key, which is amber while the dragon goes for it. It shows only near the flock, never through hills, and never with the free camera. The same key stands on the water where a thirsty dragon could drink, and goes away while it does.
- **Nobody has to search for an opponent.** An amber arrow at the edge points to one outside of the picture, and a small one hangs above it while it is far away.
- **Health appears in a fight or while hurt.** A heart on a shield marks ten red scales above the hotbar. Each holds 10 health and can fill partway. Below 30 health the red brightens. What a hit took stays amber for a moment. The opponent has a thin line above them.
- **Keep panels small.** Behind a key or a short name, a dark plate helps it stand out. Other text has a soft shadow.
- **Menus leave the game in view.** They are on the left, over a shade that fades out to the right. Only pages full of pictures or text darken the whole screen.
- **Outside the hotbar**, use flat areas, thin lines and symbols in one colour.
- **One accent colour, for what is selected or matters now.** A shape, a place or a word always says the same.
- **Few words.** Titles and menu entries are one to three words, in capitals.
- **Calm.** Nothing bounces, blinks, flies in or pushes other things aside.
- **Symbols** are clear at 30 pixels. They come from [make.py](../art/symbols/make.py), which draws them as outlines, so they are sharp on every screen.

These sizes are for a screen 1080 pixels high, and scale with the height.

| | |
|---|---|
| Font | Rubik, weight 450 for text, 600 to 700 for titles |
| Text sizes | Place names 76, titles 64, menu entries 34, lists 25, keys 20 to 24. Nothing under 17, except the keys on the hotbar with 13 |
| Distance from the edge | At least 40, with 120 on the left for menus. The hotbar slots sit 32 pixels above the bottom (3% of screen height). |
| Text | Warm white `#F7F4EB`. 66% opacity if it isn't selected, 24% for the empty part of a bar |
| Accent | Amber `#FFB52E`, which stands out from sea, sky and forest |
| Danger | Red `#ED3321` |
| Shade | Black, about 50% in the game and 80% for menus |

## Budgets

The [frame budget](3-rendering.md#frame-budget) is for a midrange card, so not every asset can be the most detailed one. These are upper limits.

| Kind | Triangles up close | Detail levels | Bones | Textures in the game |
|---|---|---|---|---|
| Dragons | 100,000 | 5 | 120 | 2048 for each large part, 1024 or less for small ones |
| Animals from the size of a sheep | 20,000 | 4 | 40 | One set of 1024 |
| Small animals, such as fish and birds | 4,000 | 3 | 16 | One set of 512 |
| Objects up to the size of a boulder | 25,000 | 5 | | One set of 1024, or the shared rock |

- The limits for dragons, sheep and boulders follow from the ones we have. Those for small animals are a first proposal.
- `tools sheep` and `tools dragon` make the simpler levels of an animal by themselves, from the full model. The trout and the deer came with their own.
- Each level has about a quarter of the triangles of the one before, and the same outline and colours.
- At most 4 bones for each vertex. As few materials as possible, one for most animals.

## Models

**All new models, with their textures, skeletons and poses, come from Python scripts for Blender 5.2 that Opus 5.6 writes.** Then anyone can rebuild a model, change it and see in Git what changed. So a correction goes into the script, not into the `.blend` file. Rocks, ground, plants and the island keep their own [generators](../CREDITS.md#where-the-assets-come-from).

- **One folder:** `art/<name>`, with the scripts in `build/` and a short README. `blender -b -P build/make.py` makes everything, with the same result every time.
- **Same directions:** in Blender, it faces -Y, stands on z = 0, and one unit is a metre.
- **Same files:** `<Name>.blend`, `<Name>.glb`, and textures `T_<Name>_BaseColor` (sRGB), `_Normal` (OpenGL, green up) and `_ORM` (red occlusion, green roughness, blue metallic).
- **Variants share one mesh:** sexes and ages have the same vertices, UVs and bones, so that the game can blend them.
- **Large files go into a pack.** Add the folder to `PACKS` in [packs.rs](../crates/tools/src/packs.rs) and to `.gitignore`, then follow [Large assets](../CONTRIBUTING.md#large-assets).

[The sheep](../art/sheep/README.md) is the example to start from. Give Opus this text, and fill in the brackets:

```
Build <what> for our game, as Python scripts for Blender 5.2 in art/<name>/build.
First read docs/8-style.md and CREDITS.md, and the scripts in art/sheep/build as an example.

Real size: <length and height in metres>. Closest view: <distance>.
Variants: <sexes, ages>. Poses: <list>. Budget: <row of the table in docs/8-style.md>.

It has to look real, as in a wildlife film: correct anatomy, natural and slightly muted
colours, detail in three sizes, no light painted into the colour texture.
Use no models, textures or scans by others.

Work in this order, and look at your own renders after each step:
1. The shape in plain clay, from the side, the front, above and at an angle.
   Compare the proportions with the real animal or object, and correct them first.
2. The light mesh, UVs, textures and skeleton.
3. Every pose. Look for skin that tears, folds or sinks into itself.
4. A picture next to a model that we already have, in the same light.
```

## Sounds

**All new sound effects and ambience come from Astra 6.3**, which means GPT-6.3 Astra with the sound generation in ChatGPT or Codex.

- **Natural and close**, like a good field recording. No music, no film effects such as booms and risers, no synthetic tones.
- **Dry.** The game adds distance, direction, echo and water by itself. So leave out reverb and background noise.
- **Size is audible.** Larger means lower, slower and heavier.
- **Voices are animals:** breath, throat and chest. No words, and no human voice that one can recognise.
- **Interface sounds** are short, soft and rare, under 0.7 seconds.
- **What is heard often needs variations:** 5 for steps, 3 or 4 for strokes and impacts, 2 or 3 for calls. They differ like two steps of the same animal, not like two animals.


## Before you send it

- [ ] Next to existing assets, it looks or sounds as if it came from the same film.
- [ ] A model was checked from the closest view, from far away, at noon and with a low sun.
- [ ] Motion was watched in the game from start to stop, also when interrupted halfway. Nothing jumps, freezes or repeats exactly.
- [ ] UI is easy to read over bright clouds, over the sea and at night, also in a small window.
- [ ] A sound was heard in the game, ten times in a row, and doesn't annoy.
- [ ] It keeps to its budget or its file format.
- [ ] The script is in the pull request, or for a sound, the text that you gave Astra.
- [ ] [Credits](../CREDITS.md#adding-something) has a row for it.
