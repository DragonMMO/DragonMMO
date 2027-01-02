# Rendering

## Hardware targets

| Tier | Example PC | Goal |
|---|---|---|
| Minimum | RTX 3050 class, 6 cores, 16 GB RAM | 1080p, Low to Medium, upscaled, 60 fps |
| **Reference** | **RTX 4060 class with 8 GB, 6-8 cores, 16 GB RAM** | **1080p, High, 60 fps. 1440p with upscaling** |
| High end | RTX 5070 and up | Longer views, better clouds, ray tracing later |

This matches what people own. In the [Steam survey for November 2026](https://store.steampowered.com/hwsurvey/), 8 GB is the most common video memory size (35%), 1080p the most common resolution (50%), and 16 GB the most common RAM size (41%).

## Where the beauty goes

We can't be best at everything, so the effort goes where a flying dragon looks:

1. **The dragon.** On screen all the time. Scales, wet and dry skin, light glowing through wing membranes.
2. **The sky.** Physically based atmosphere and volumetric clouds you can fly through.
3. **The long view.** Terrain, forest and sea all the way to the horizon.
4. **Water.** Coast, lake and river.

Science helps here too. Our thicker air scatters more light, so distance haze is stronger than on Earth. That looks good and hides far-away detail we can't afford.

## Frame budget

Targets on the reference PC at 1080p High. That PC hasn't been measured yet, only simulated (see below).

| Pass | GPU time |
|---|---|
| Culling, terrain, foliage, dragons | 4.0 ms |
| Shadows | 2.0 ms |
| Lighting and ambient occlusion | 2.0 ms |
| Atmosphere and clouds | 2.0 ms |
| Water, wings, particles | 1.0 ms |
| Anti-aliasing and upscaling | 1.0 ms |
| Post effects and UI | 1.0 ms |
| **Total** | **13.0 ms** |
| Spare, out of 16.6 ms | 3.6 ms |

| Video memory | Budget |
|---|---|
| Textures | 2.5 GB |
| Meshes | 1.0 GB |
| Render targets | 0.6 GB |
| Terrain | 0.5 GB |
| Shadows | 0.3 GB |
| Everything else | 0.6 GB |
| **Total** | **5.5 GB** |

On the CPU, one simulation tick gets at most 4 ms, and preparing a frame gets at most 4 ms.

### Measurements

`tools speed` at 1080p on an RTX 5090, 1 January 2027. It flies past the nest, along the sea cliffs, through the canyon and the needles, over meadow, lake and summit, and into the clouds. There is no dragon, no fire and no gameplay in it.

| | Usual frame | Slowest twentieth |
|---|---|---|
| High | 1.9 ms | 2.7 ms |
| Medium | 1.5 ms | 2.1 ms |
| Low | 1.2 ms | 1.6 ms |
| Processor, held to 6 cores, without [sending](#how-it-works) | 0.4 ms | 0.9 ms |

On High, trees with cliffs and shadows cost the most (0.6 and 0.2 ms, and 1.3 and 0.5 ms in dense places). The game takes 2.1 GB of video memory at 1080p, and 0.8 GB of RAM.

`tools speed across` flies over all land from west to east at 250 m/s and shows what is in memory on the way. In a test world with a second copy of the island 8 km away, the card always held the same amount.

Those numbers are for 10 in the morning. `tools speed hours` flies once for each hour. The slowest twentieth is between 2.8 and 3.3 ms at every hour, and worst at 17:00, when shadows are long.

**No mid-range card has been measured yet**, only this one with a seventh of its time. An RTX 4060 has 6.9 times less computing and texture power than this card, 6.6 times less memory bandwidth and 3.6 times less pixel fill ([RTX 5090](https://www.techpowerup.com/gpu-specs/geforce-rtx-5090.c4216), [both](https://fpsbench.com/compare/gpu/nvidia-geforce-rtx-4060-vs-nvidia-geforce-rtx-5090)). So `tools speed 5` and `tools speed 7.6` fly the same way at 60 m/s with a budget that is so many times smaller, and the drawing scale has to hold it. The second one is harsher than any single part of that card:

| As if | Usual frame | Slowest twentieth | Frames under 16.7 ms | Usual scale | Lowest scale |
|---|---|---|---|---|---|
| High, 5 times slower | 9.3 ms | 12.6 ms | 100.0% | 1.00 | 0.68 |
| High, 7.6 times slower | 11.2 ms | 14.3 ms | 99.9% | 0.82 | 0.46 |
| Medium, 7.6 times slower | 9.5 ms | 13.4 ms | 100.0% | 0.66 | 0.36 |
| Low, 7.6 times slower | 8.9 ms | 11.7 ms | 100.0% | 0.60 | 0.46 |

The table above is calculated. `tools speed together` is a real load instead: many copies of the game run on this card at once, each at 1080p and 60 frames per second for two minutes. If seven keep up, a card with a seventh of the power should too.

| Copies at once | Frames per second | Frames in time | Usual scale | Lowest scale |
|---|---|---|---|---|
| 7 on High, 10:00 | 59.5 to 59.8 | 99.3% to 99.6% | 0.84 to 1.00 | 0.52 |
| 7 on High, 17:00 | 59.4 to 59.9 | 99.1% to 99.9% | 0.78 to 1.00 | 0.48 |
| 7 on Medium, 10:00 | 60.0 | 100% | 0.74 | 0.74 |
| 7 on Low, 10:00 | 60.0 | 100% | 0.60 | 0.60 |
| 5 on High, 10:00 | 60.0 | 100% | 1.00 | 1.00 |

This load leaves nothing to spare, so nothing else may use the computer meanwhile. When other programs ran next to it, single runs fell to 23, 49 and 53 frames per second. The same runs held 59 when repeated on a quiet computer.

Without the drawing scale, seven copies on High only reached 40 to 53 frames per second when that was tried, before far cliffs got simpler. So a card like the RTX 4060 holds 60 on High by drawing fewer pixels in dense places. Cards of other makers and older processors can still behave differently.

**Fire** costs nothing until a dragon breathes it. A whole breath at 1080p on High, with its sparks and smoke, takes 0.08 to 0.25 ms to draw on the RTX 5090, depending on how close it is, without its light on the land. By the factors above, that is about 0.6 to 1.8 ms on an RTX 4060.

**Fireballs** cost less than breath. A dragon that throws one after the other adds 0.05 ms for the fire, and 0.12 ms in the slowest twentieth of the pictures, measured like the breath.

**Burning land** costs nothing until something burns either. On the same card, a dragon that sets a meadow or a few trees on fire takes 0.5 to 0.7 ms on High and 0.35 to 0.45 ms on Low, with its breath, which was still made of the dearer gas. With 11,000 m² of meadow and more than 700 trees on fire at once, flames and smoke take 1.6 ms on High and 0.8 ms on Low. Burnt land that is cold again is only a colour.

### A crowd of 128

A server will hold up to 128 dragons. `cargo run --release -p client --example crowd` lets that many fly over the largest forest together, and all of them breathe fire into it for 7 s. With the word `brawl`, they stand close together on the meadow, bite and claw each other, and then breathe fire at each other. With `joining`, most of them only come on the way. It runs the code of the game without its window, and also says what the renderer had no room for. Add `-- window` to watch it in a window instead.

These are frames of one player in the crowd on High at 1080p, on an RTX 5090 with the processor held to 6 cores (`threads=6`), 1 January 2027. The second number is the slowest twentieth.

| Milliseconds | All fly | All breathe | The forest burns | All fight in fire |
|---|---|---|---|---|
| **Processor, whole frame** | 2.6 and 3.0 | 5.2 and 6.0 | 4.4 and 5.7 | 6.2 and 7.1 |
| Simulation tick (budget: 4) | 1.0 and 1.2 | 2.0 and 2.4 | 1.4 and 1.9 | 2.5 and 3.0 |
| Drops of all breaths, made again by the client | 0 | 0.6 and 0.8 | 0.3 and 0.6 | 0.6 and 0.8 |
| Preparing the picture (budget: 4) | 0.4 and 0.6 | 0.9 and 1.3 | 1.1 and 1.5 | 1.1 and 1.4 |
| Sending it to the card, on a thread beside all that | 0.4 and 0.6 | 0.8 and 1.1 | 0.8 and 1.1 | 0.8 and 1.1 |
| **Card, whole frame, High** | 2.4 and 2.7 | 4.4 and 5.8 | 5.4 and 6.4 | 4.5 and 5.3 |
| Card, Medium | 1.8 and 2.0 | 3.2 and 4.1 | 3.9 and 4.6 | 3.4 and 3.8 |
| Card, Low | 1.3 and 1.4 | 2.4 and 3.0 | 2.7 and 3.1 | 2.6 and 2.9 |

These are for 10 in the morning. In the evening and at night, `hour=17.5` and `hour=23`, the slowest twentieth on the card takes up to 0.6 ms more, most in a fight in fire at night. `size=2560x1440` draws a larger picture, which nobody has measured with so many dragons yet.

So a full server holds 60 frames per second on this computer, with time to spare. In the first version, 128 breaths took 22.4 ms of the processor and 6.7 ms of the card.

**On a slower card** the drawing scale has to help. `together=7` runs seven such crowds on this card at once, all at the same moment and each at 60 frames per second, so each one really has only a seventh of it. With `processors=12`, each also has only six cores of this processor, with a cache of their own. These are the least and the most of all copies in one to three runs:

| 7 at once | Frames per second | Frames in time | Usual scale |
|---|---|---|---|
| High, all fly | 60.0 | 100% | 0.70 to 1.00 |
| High, all breathe | 60.0 | 100% | 0.36 to 0.70 |
| High, the forest burns | 60.0 | 100% | 0.36 to 0.52 |
| High, all fight | 60.0 | 100% | 1.00 |
| High, all fight in fire | 60.0 | 100% | 0.36 to 0.54 |
| High, all throw fireballs | 60.0 | 100% | 0.36 to 0.64 |
| High, 96 of them join on the way | 60.0 | 100% | 0.36 to 0.94 |
| Medium, the same without fireballs | 60.0 | 100% | 0.36 to 0.75 |
| Low, the same without fireballs | 60.0 | 100% | 0.30 to 0.60 |

A picture is in time if it is done two frames after its tick began: one to prepare it, and one to draw it while the next one is prepared.

**The price is sharpness:** while everything burns, High and Medium draw 0.36 to 0.54 of the pixels along each side, and Low 0.30 to 0.44. With five copies instead of seven it is 0.36 to 0.86 on High. Once there is time to spare again, the picture gets all of its pixels back within 5 s.

**To test another computer**, run `cargo run --release -p client --example crowd -- 128 high together=1` on it, with and without `brawl`. It draws fewer pixels when it has to, as the game does, and says how many frames per second it reached.

**Few cores are enough, but they have to be fast.** With four, two or even one core for each copy, High still holds 60 in flight and in the fight. Only in the fight in fire, single copies with one core fall to 59.7. When the copies share their caches, each one's processor needs almost twice as long for a frame, and they hold 60 too, apart from one copy that had 59.8 for a while. Much of the work comes one after the other, so a slower core costs more than a missing one. If each of six cores were half as fast as here, the fight in fire would take 12.4 of the 16.7 ms. That is calculated, and no older processor was tried.

`slower=7.6` needs only one copy: it divides the budget by 7.6 and multiplies the times. That says what each part would cost on such a card, in milliseconds, and 16.7 are 60 frames per second:

| As if 7.6 times slower | All fly | All breathe | The forest burns | All fight in fire |
|---|---|---|---|---|
| High | 14.0 and 15.1 | 13.7 and 14.9 | 12.7 and 13.8 | 13.2 and 14.7 |
| Medium | 13.3 and 14.9 | 13.1 and 14.7 | 12.5 and 13.7 | 13.4 and 14.9 |
| Low | 9.9 and 10.7 | 13.9 and 14.7 | 12.7 and 14.0 | 13.2 and 14.3 |

At most 12 of 840 frames come late in a fight. Some runs count up to 50, in stretches of about 185 ms, because this card lowers its clock when one copy leaves it idle most of the time. With `together`, the card is busy, and they are gone.

- **All 128 breaths are drawn**, and all have the same [jet](#fire). Seen by the player, 128 of them with sparks and smoke take 0.9 ms, and 1.5 ms in the slowest twentieth. In the fight they fill the picture, and take 2.6 and 3.3 ms.
- **128 dragons that all throw fireballs** as fast as they can cost less than 128 that breathe. Add the word `fireballs` to measure it. All of them charge a full one and let go together, so up to 125 balls are in the air at once. On 31 December 2026, on all cores, the simulation took 1.5 ms instead of 2.8, the card 4.1 ms instead of 5.2, and the fire alone 0.3 ms instead of 0.8. While the forest burns after that, it is 4.5 ms instead of 6.5 for the whole picture.
- **Nobody waits for who joins.** Each dragon has a shape of its own, which takes 5 to 7 ms to make. A thread beside the game does that, and whoever comes is seen some pictures later. While 32 join at once, the longest picture takes 4 to 5 ms of the processor. In the same test it was 50 to 52 ms when each picture made the shapes that it needed.
- **Dragons have five levels of detail**, from 114,500 triangles to 2,200. All of them have wings, head and horns, and the light on them is nearly the same, so they change soon. A shadow never comes from a simpler one than the picture shows. Parts of that would lie in front of the finer one, and make dark patches on closed wings that look like holes. See `simpler.rs`, which makes them.
- **All burning land has its flames.** It has room for 256 pages, and far flames are joined into larger boxes.
- **Several cores share the work:** the drops of all breaths, the poses of all dragons, and the crowns that burn. Trees, fire and the rest of a picture are prepared at the same time. Sixteen drops of a breath look at the land and its trees together, because they are close to each other.
- **A snapshot has 95 kB**, and 108 kB in the fight. Sent whole 60 times a second, that is 46 Mbit/s for each player and 6 Gbit/s for the server.

## How it works

- **GPU-driven.** The GPU decides what is visible and builds its own draw list. The CPU doesn't loop over trees.
- **Frames are sent on a thread of their own.** What was written down for the card goes to another thread, which sends it and shows the picture, while the game already works on the next tick. There is never more than one frame on its way, so nothing is shown later than before.
- **Deferred shading** for solid objects. A separate forward pass handles water and particles. Wing skin is solid too, but lets the sun shine through. That light gets in on the side of the sun, so its shadow is looked up there and not on the side one sees, and it fades where the sun only grazes the skin.
- **Temporal from the start.** Every object writes motion vectors, because anti-aliasing and upscaling both need them. Adding them later is painful.
- **Fully dynamic light.** The sun moves, so nothing is baked. It is made of sun shadows, sky light, dark corners, and light that things send to each other.
- **What hides the sky also sends light.** `corners.wgsl` looks around each place for what stands in the way of the sky, and takes its light from the last frame. So grass colours the belly above it, and a sunlit cliff warms the shade next to it. It only knows what is in the picture.
- **Small things have shadows, too.** A shadow map misses what is smaller than its pixels, so `touched` in `lighting.wgsl` looks a little way towards the sun in the picture. Blades, scales and stones then stand on the ground. One leaf or blade in the way takes a quarter of the sun, and many of them take more.
- **Shade is in the air, not only on things.** `shafts.wgsl` looks how much of the air before the eye gets sun, for the first 160 m, and clouds shade the haze behind it. Without that, woods looked milky.
- **A simple pass list.** Passes run in a fixed order, and each has its own GPU timer. Low, Medium and High change resolution, detail, view distances and sample counts.
- **Our own temporal upscaler.** Low draws 60% and Medium 75% of the pixels along each side, and anti-aliasing fills in the rest. Each pixel knows how many frames are in it, so what comes into view is smooth after a few of them, and what stands still gets calmer. At night, the last frames follow the flicker of a fire on the ground, or its light would wipe out all fine detail there. Soft parts of the picture are sharpened more than clear edges. Where fewer pixels are drawn, each one fades into the next, so none shows as a square, and textures are read as sharply as the screen needs them.
- **The scale holds the frame rate.** When the card needs more than 14.5 ms for a frame, `pace.rs` draws fewer pixels, down to 0.36 along each side, and more again when there is time. It counts slow frames instead of taking their mean: 4 far over the budget or 7 a little over it are enough, and a single hitch changes nothing. If it has to fall twice within 40 frames, something is growing, such as a fire, and it aims lower than it has to. About a quarter of the work for a whole picture stays the same with fewer pixels, and the scale counts with that, or it would stay low although there is time. The game starts with 0.7 of the scale and chooses after 20 frames, so a slow card has no slow first second. Triangles, shadow maps, and the steps through fire and clouds follow the pixels within a few tenths of a second, so nearly all passes get cheaper together, but no wood changes in a single frame.
- **Everything mirrors the sky** as sharply as it is smooth: wet eyes show the horizon, scales only which side is bright (`mirrored` in `lighting.wgsl`). A crown far away has one direction in the picture, but its leaves hang at all angles. So it scatters that light to all sides, or woods towards the sun would look frosted. Inside a crown, a leaf mirrors other leaves more than the sky, which keeps it green.
- **Skin has more detail than its pictures.** From close by, noise adds pores and scratches to scales and horns and creases to wings. Each scale is worn in its own way. Far away, many scales share a pixel, and it gets less shiny instead of glittering. Eyes are wet, and the iris lies behind the clear skin (`dragon.wgsl`). `tools looks <file> face large usual` shows it.

Working today: land, forest and grass, sun shadows, ambient occlusion, atmosphere, clouds, sea, lake, rivers, fire, burning land and the dragon with its glowing wing skin. Collisions throw up dust, clods and leaves. Still missing: DLSS.

## The wind of a dodge

Air can't be seen, only what it carries. So the wind of a [dodge](9-combat.md#what-is-built) is made of things that are really there:

- **Threads of mist** come off the wings where the air tears at them the hardest, as behind the wing tips of an aircraft in a tight turn. In a roll they draw a corkscrew. Each one is a line through the places where the wing was, so it is smooth at any frame rate. Within 1.3 s it drifts, gets wider and falls to shreds. The code is [trails.rs](../crates/render/src/trails.rs).
- **Air** that the wings push away shows as thin veils and short streaks of fine drops, once at the first beat and once when the wings catch it.
- **What lies below** moves when the dragon is lower than 8 sizes: a flat veil of dust and blades of grass, sand, or spray and rings on water. Close to trees a few leaves come off.

None of it pushes anybody, and none of it is in the simulation. [gust.rs](../crates/rig/src/gust.rs) sees in the snapshots that somebody dodges, so it works for every dragon. At 1920x1080 all of it takes 0.1 ms on an RTX 5090.

`cargo run --release -p client --example dodge -- <folder>` makes sheets of pictures of dodges in all directions, low over a meadow, a wood and a lake, and in the evening.

## A world larger than the memory

What the card holds of the world has a fixed size, however large the world is.

- **Land lies on five sheets around the camera**, one for each scale of the tiles. Each has 8 × 8 tiles and covers twice as many metres as the one before, up to the whole world. They blend into each other. When the camera moves on, new tiles take the places of old ones. `mosaic.rs` does that, and the functions about land in `shared.wgsl` choose the sheet, so other shaders never have to.
- **Trees and rocks have 768,000 places**, see `crowds.rs`. Large ones are there up to 8 km away and small ones up to 3 km. If that is too many, those that are farthest have to wait. They thin out before their edge, and from there on the ground of woods has the colour of crowns.
- **Shadows of mountains** come from two maps: 4 m around the camera, and 16 m for the whole world.
- **Nothing on the card may depend on the place of a tree in the list**, because that place changes whenever its tile comes back.

## Fire

`jets.rs` draws each breath as a chain of round, tapered pieces along its drops, with flames made from noise. So the flame bends with every turn of the head, and all dragons have the same fire. `fumes.rs` leaves black smoke where it burns out.

- **The simulation decides where the fire goes.** The pieces follow its drops of burning liquid. Whatever fire does to the world has to follow from the drops, not from the picture.
- **The flame is always where the drops are.** Until 31 December 2026, the nearest breath was gas that the card moved through a block of cells. It curled around trunks and rocks, but when a dragon swept its head from side to side, more than half of the drops were outside the block and burned unseen. A new kind of fire has to pass the scene `sweep` below.
- **Flames roll and churn.** Eddies of four sizes grow with the jet, each with bright hills and dark folds. The two smallest are left out where nobody can see them. Every change between sizes is gradual, or a seam would show.
- **It burns up from the outside, in shreds, and turns into black smoke.** Some of the burning gas becomes a puff that slows down, rises, spreads and thins out within 4 s. All puffs share their curls, so they look like one cloud.
- **Smoke has a budget.** When many dragons breathe, or far away, each one makes fewer and larger puffs, and there are never more than 512. Otherwise the smoke of 128 dragons would cost more than their fire.
- **Nobody flies blind.** A puff that is close to the eye fades.
- **Sparks fly along** with jets that are nearer than 220 m.
- **It begins in the throat**, softly and round. Otherwise its end would float in front of the teeth.
- **It is drawn as sharp as everything else**, together with the flames on the land, as long as there is not too much of it. Once flames cover the picture about three times, one behind the other, they are drawn at half the size. `fire` in the quality settings says from when on.
- **What nobody sees isn't drawn.** Flames are drawn from near to far in parts, each as large as all before it. After each one, pixels that are full of fire are shut, and nothing behind them costs anything (`fire_shut.wgsl`). In a fight of 128 that saves a third of the time. More parts would cost more than they save when the picture is small, because the card waits between them.
- **Boxes lie close around what is in them**, along a jet, and leaning with the smoke in the wind (`corner` in `volumes.wgsl`). Every pixel of a box costs something, also if nothing is there.
- **Its noise is folded into itself**, like gas that swirls (`fire_noise.wgsl`). It has smaller versions for what is far away, which look calmer and are quicker to read.
- **Hot air shimmers.** What stands behind flames and the air above them trembles by a few thousandths of the distance (`hot_air.wgsl`).
- **Eyes get used to it.** At night the rest gets darker while a fire burns close by, and colours come back.
- **A jet must not flicker.** Its flames move along it at half the speed of the drops, and the noise turns with the jet. Its pieces slide along it and none comes or goes. Never multiply a direction by a distance that keeps growing: the slightest tremble of the head then throws all flames about.
- **Three lamps fly with each jet** and light land, water and animals. Of these and the lamps of the burning land, the sixteen that matter most to the eye shine, and a lamp that has to make room fades first. Each is as large as the part of the jet that it stands for, so the light has no bright spot below it.
- **Fire casts shadows**, but only of what is in the picture and close to the place, because `lighting.wgsl` looks for it in the picture. A single blade of grass takes only a part of its light, so a meadow is lit as far as the fire shines. Smoke and the air take light from it, too. In the air it is a halo around the flames, wider in mist, so that the night behind them stays dark and keeps its stars.
- **Its light keeps its colour.** Close to a fire at night, the land would be too bright for eyes that are used to the dark, and turn yellow. `bearable` in `lamps.wgsl` holds that back.

`tools film <folder> 4913 fire sweep jaws` shows it as strips of pictures: from the side, from side to side in flight, and the mouth from close by. `cargo run --release -p client --example fire -- <folder>` takes pictures at full size, by day and at night, over a meadow and in the forest. Names of shots after the folder choose some of them, and `every` keeps all pictures, to look for flicker.

### Dragons on fire

The simulation says which drops of a breath hit another dragon, and on which of its 14 pieces. The client finds the same from the poses, so nothing has to be sent. `scorch.rs` in `rig` turns that into heat and soot for each piece, and `blaze.rs` draws it:

- **The jet ends where most of its drops land.** Its end is round and soft there. If only a few drops hit, the jet goes on.
- **A splash** spreads from there over the body and to its sides, and throws sparks and burning clods.
- **Flames cling to every hot piece**, lick along the skin and stream away with the air. They sit on the bones of the picture, not on the body of the simulation, because the young are drawn with other proportions.
- **Skin glows and gets black** where it burns. That is a number for each bone, so it moves with the body.
- **There are never more than 480 boxes** with flames on bodies, the nearest first. Far away, only the hottest pieces have flames.

`cargo run --release -p client --example scald -- <folder>` makes sheets of pictures of all that, from the real game: from behind, beside, below and far away, at night, with the young, and as the one that burns sees it. Add `every` to look for flicker. In these pictures all fire together took 0.1 ms on the RTX 5090, and at most 2 ms when it filled the picture.

### Fireballs

A ball of fire is made of three kinds of boxes that the card looks through, all in `balls.rs` and `blasts.wgsl`:

- **The ball** is white inside and round in front. Its flames stream back and tear into shreds. The air holds the outside back, so all of it is swept like a comet. It grows between the jaws first, where it draws in sparks. There it gets wider with the cube root of the oil in it.
- **The trail** hangs in the air where the ball flew. Shreds of flames go out in it one after the other, and then it is thin black smoke that drifts with the wind.
- **The burst** is a short flash out of which billows roll. How wide it is at which moment follows from [how much oil](9-combat.md#a-fireball-is-burning-oil) was in the ball. Their outside gets dark first, so the fire shines out of the creases. After about a second it is black smoke that rises, thins out and is gone within 5 s. On water it turns to white steam.

Embers and clods fly out of it, dust or spray goes up, and the land catches fire in the simulation. One lamp flies with the ball and one lights the burst, among the sixteen. The more bursts there are at once, the sooner their smoke is gone, and there are never more than 72 of them in a picture. Smoke close to the eye fades, as with the breath. All of this has a shader of its own, so the breath got no slower.

`cargo run --release -p client --example fireball -- <folder>` makes sheets of pictures of all that, from the real game. On the sheet `lead`, another dragon crosses the way and the ring follows the small circle. `half` throws balls that are only half full. Add `every` and look at consecutive pictures after any change, because flicker shows only there.

## Burning land

The land has a map with a square for each half metre. A square only stores when it caught fire and how hot it burned, and a tree stores when, where and how far it burned. `burnt.wgsl` turns that age into flames, embers, char and ash, and into leaves that are gone. So nothing has to be sent or stored while it burns, everybody sees the same, and black land costs as little as green land.

- **The simulation lights it.** Drops of the breath heat what they touch, and fire creeps on through dry grass until it dies out. Stone only gets sooty, and sand and water don't burn. `ontology/data/dragon/fire.jsonld` has the numbers.
- **Trees burn from where they were hit.** The fire climbs through the crown, takes the leaves with it, and leaves the wood. Large crowns burn in billows with gaps between them, so one sees branches and sky through the fire.
- **Flames and smoke** are drawn only inside boxes around what burns, as sharp as the breath. There are at most 8192 boxes, the nearest first. Boxes that are far away are joined, and what is outside the picture is left out.
- **Far trees that burned** need a picture without leaves. The card takes those a few rows per frame, and only of kinds that burn, in the order in which they catch fire. One kind takes less than ten frames, and leaves are gone after about a second.
- **Its lamps** stand where it burns most, and share the sixteen places with those of the breath.

## The landscape from every distance

A dragon sees the same place from the ground, from 100 m up and from 5 km away. So things don't appear or vanish at some distance. They turn into something cheaper that looks the same.

| What | Close | Far |
|---|---|---|
| Grass | Single blades, up to 400 per square metre in front of a hatchling. With distance there are fewer and wider ones, until they sink into the ground | A ground texture with the same colours, flowers and wind. It rises and falls like the tufts |
| Flowers and tall grass | Whole plants with every petal, for eyes a hand's breadth away. A second, simple form has the same stems, and small cones for flowers | Drifts of colour on the ground |
| Trees | Models with less and less detail. The mesh is only rough kites: the shader cuts each one into leaves or needles of natural size, as far as one can see them. Between two levels the game makes another one when it starts, with leaves of a size in the middle, so each step is small | Pictures of the same tree from many sides, with depth and direction, so sun and shade stay right |
| Cliffs | Models of real rock layers, placed in front of everything steep | The same models with less detail, down to a few dozen triangles. The simplest ones are made when the game starts (`simpler.rs`), because thousands of pieces are in the picture, most of them a few pixels large |
| Mirrors in water | What the picture shows | The land from the map in plain colours, where the picture ends |
| Rock and ground | Colour follows from the place in the world, so no seam shows where a cliff meets the land. Broken beds 11 m wide, and up close cracks, chips and pits | A second rock texture made for that range: beds, ledges and cracks, 64 m and 290 m wide. Broken blocks lie on slopes |
| Shadows | Four maps. The near ones are new in every frame | The far ones are new in every second and fourth, and trees cast them with their pictures |
| Beaches | Waves roll in, break and run up the sand. They slow down and stand closer where it gets shallow | The same waves as lines of foam |
| Rings on calm water | Where lips touch it, or a trout breaks through it, waves run out in rings that tilt the surface and bundle light. The nearest 16 places, see `rings.rs` | The same |
| Streams | Water lies on the ground, runs over steps with foam where it is steep, falls freely where the ground drops away, and tears into strands with spray at the foot. Its foam runs downhill and never jumps back | The same |
| The lake | Clear enough to see its plants. Silt sinks in it, so it is clearer than a river. Gusts roughen it in patches, and between them it is a mirror | The same |
| Turf on cliffs | Dry and in tufts, with moss at its edges, because little earth holds little water | The same |

- **Nothing swaps at once.** While a model changes to one with less detail or to its picture, both are drawn and share the pixels between them. Anti-aliasing turns that into a soft change. It takes at least 10 m of flight, so near things don't change within two frames, and trees only become pictures 45 m away or farther.
- **Pop-in is measured.** `tools pops` moves the place that detail is chosen from as a flight would, but not the camera. So everything that differs between two pictures is pop-in. It looks at 60 places on each quality level. Before models shared pixels, 0.33% of the picture jumped in a usual step on High, and 14% at the worst place.

| Share of the picture that jumps in a step | High | Medium | Low |
|---|---|---|---|
| Mean | 0.024% | 0.034% | 0.049% |
| Up to 10 m above the ground | 0.17% | 0.22% | 0.31% |
| 10 to 50 m | 0.012% | 0.025% | 0.040% |
| 50 to 200 m | 0.005% | 0.006% | 0.006% |
| Over 200 m | 0 | 0 | 0 |
| Worst place | 0.45% | 0.49% | 0.58% |

What is left near the ground are mostly single blades of grass.

It also says how much the picture flickers from frame to frame while nothing moves, which is what anti-aliasing has to keep low.

- **Textures are read finer than the drawn pixels need.** Anti-aliasing puts the picture together from many frames, so it can show that. Low and Medium get nearly the same sharpness on rock and ground as High.
- **Only shadows that can be seen are drawn.** A tree is left out if its shadow can't fall into the picture, or if it stands in the shadow of a mountain. With a low sun, the map of the woods takes over far shadows sooner. Before that, the slowest places at sunset took more than twice as long as at noon.
- **What is too small to see makes a surface rougher.** Bumps vanish in the smaller versions of a ground texture, so those get a higher roughness (`mean_shape` in `land.rs`). Blades and small plants, which are lit like the ground, do the same. Otherwise a meadow would shine like a polished floor in front of a low sun.
- **Colours come from one place.** `ground.wgsl` and `meadow.wgsl` decide them for land, cliffs, blades and the far view alike.
- **Trees shade each other** in the far shadow maps through the depth in their pictures. Without it, forests looked flat from above.
- **Clouds** stand 1,350 m above the sea, reach 1,250 m up, and can be flown through. A map says where they are, noise carves them, and both are shared with the shadows on the land and in the haze. Their edges are thin and drawn out, because real ones dissolve in dry air.
- **Water has one set of numbers** for what it takes and scatters, in `under.wgsl`, whether one looks at it or swims in it. Deep water is dark blue, and near land it turns turquoise. Waves that are too small for the simulation come from its smallest square once more, and those below that make the surface rougher. Under water, waves throw a net of light on the ground and beams into the water.
- **Rock is put on from the sides that its triangles really face.** With smooth normals alone it smeared under ledges.
- **No crown is black inside**, because light that went through a leaf is green and gets far. The thinnest twigs vanish near the eye together with their leaves.
- **Bark is laid when a tree loads**, so that its picture has natural proportions on every trunk.
- **At night** stars turn around the pole, the Milky Way shines, and colours fade to blue as they do for our eyes.
- **Right in front of the eye** leaves shrink away and small plants bend aside, so that nothing fills the picture. Leaves that a kite would cut move inwards.
- **Pictures of trees are files**, made by `tools portraits`. After a change to a tree, make them again.

## What wgpu allows

Checked against wgpu 31.0.1 (4 December 2026).

| Fact | What we do |
|---|---|
| GPU-counted multi-draw works on Vulkan and DX12, not Metal | Base the renderer on it. No macOS for now |
| Partially filled texture arrays work on Vulkan and DX12, not Metal | Same |
| The pipeline cache is listed as Vulkan only | **Vulkan is our one supported backend** |
| `dlss_wgpu` 7.0 matches wgpu 31, Vulkan only | Offer DLSS as an option later |
| We found no ready-made FSR for wgpu | We wrote our own temporal upscaler. It works on every card |
| Mesh shaders exist but are marked experimental | Not needed for the demo. Use compute culling |
| Ray queries are marked experimental, and sources conflict on platform support | Test early, but depend on them for nothing |
| We found no sign of async compute | Budget as if every pass runs one after another |

## Keeping it fast

Our development PCs may be far faster than the reference PC, which makes slow code feel fine. So:

- **Only the reference PC counts.** From milestone 2 on, a milestone isn't done until it runs well there.
- GPU timers are in the game from the first milestone. F3 shows them.
- A fixed fly-through of the island runs on every rendering change. If a pass goes over its budget, we fix it or take the time from another pass.
- We build on Low and Medium too, not only High.

## Later, not now

Ray-traced bounce light, mesh shaders or virtual geometry, FSR, snow and seasons, and macOS.
