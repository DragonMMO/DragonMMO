# Flight and biology

## The cheats

With real air and real muscle, our model stops working at about 360 kg, and even that is only for short bursts. The largest known pterosaurs are estimated at 200-250 kg. Our adults weigh 4.9 tonnes and are 20 m long. To get them into the air, and to make them easy to steer, we change eight things and keep everything else real:

| Cheat | Real | Ours |
|---|---|---|
| Thicker air | 1.225 kg/m³ | 1.84 kg/m³ (1.5×) |
| Stronger tissue: muscle, tendon and bone | about 47 J per kg of flight muscle per wingbeat | about 240 J (5.1×) |
| Simple flight, on key poses | Lift, drag and strength decide where a flyer can go, and nothing this heavy can hover | It goes where the player wants at [set speeds](#flight-on-key-poses), and stands in the air without getting tired, though it sinks slowly there. Its path bends with up to 3.4 times its weight, and 6.5 times in a fast dive |
| Still air | Wind, gusts and rising air carry whatever flies | No air moves a dragon. The wind is only there to see |
| Breath weapon | Bombardier beetles mix two chemicals into a boiling spray | The same idea with far more energy: the two liquids burn as soon as they meet. A stored reserve lasts for 7 seconds and refills in 25. It [sets land on fire](3-rendering.md#burning-land) |
| Snap | A wing pushes over its whole stroke | One hard beat throws an adult 9 m aside in 0.6 s. On the way it closes its wings and rolls over once around its own length, and then they open and catch it. It costs a twentieth of its strength, and the next one takes over a second. For the first third of a second no jaws catch it |
| Tough bodies | Nothing this heavy survives hitting the ground at 80 m/s | It tumbles, gets up after a second or two, and keeps at least 10 of its 100 health |
| Quick meals | A large reptile lives for weeks on one big meal, and a roast takes hours | A full belly lasts an adult for 35 minutes, and one good breath toasts a sheep |

Gravity is normal. Any new cheat must be added to this table.

**One number sets how large adults are:** `SCALE` in `crates/flight/src/anatomy.rs`. The model is 11.8 m long, and an adult in the game is 1.7 times as long. Weight grows with length × width × height, so it is 4.9 times as heavy. Tissue has to be 1.7 times as strong on top of the 3 times that the size of the model needs. In return an adult flies just like a small one, only √1.7 times as fast and as slow to react, and the trained reflexes stay valid. A hatchling has its own weight there, `HATCHLING`: 625 kg and 10 m.

## What the numbers say

| Stage | Mass | Wingspan | Stall speed | Best glide speed | Climb, short burst | Climb, sustained | Tight turn radius |
|---|---|---|---|---|---|---|---|
| Hatchling | 625 kg | 13 m | 13 m/s | 23 m/s | 4.1 m/s | 1.0 m/s | 25 m |
| Juvenile | 980 kg | 15 m | 14 m/s | 25 m/s | 3.7 m/s | 0.7 m/s | 29 m |
| Subadult | 2,460 kg | 20 m | 16 m/s | 29 m/s | 2.8 m/s | 0.2 m/s | 39 m |
| Adult | 4,900 kg | 25 m | 18 m/s | 33 m/s | 2.1 m/s | **-0.1 m/s** | 49 m |

These are first estimates from a simple power model. On trained reflexes the dragon in the game is a full body in the air, and flies like this:

| Mass | Glide speed | Climb, short burst | Climb, sustained | Turns around in | Speed in a short, steep dive | Lands from two wingspans up in |
|---|---|---|---|---|---|---|
| 625 kg | 19 m/s | 4.4 m/s | 1.4 m/s | 6.5 s | 45 m/s | 12 s |
| 980 kg | 20 m/s | 3.8 m/s | 1.1 m/s | 7.6 s | 49 m/s | 13 s |
| 2,460 kg | 24 m/s | 3.0 m/s | 0.5 m/s | 8.8 s | 56 m/s | 17 s |
| 4,900 kg | 26 m/s | 2.5 m/s | **-0.1 m/s** | 12 s | 65 m/s | 19 s |

The adult is slower than its estimate and climbs a little better in a burst. The numbers come from `trainer exam` and the tests in `flight`, and change a little with every training. These are scaled from the last exam, when adults were 24 m long, and not yet measured again.

**This is the heart of the design: growing up changes how you play.**

- **Small dragons** turn tightly, get off the ground quickly and hide in forests. They are slow and weak.
- **Large dragons** are fast and powerful, but they need room to turn, to land and to get going.
- Rising is free at every size, and only Shift costs strength. It lasts for about a minute, and comes back in another one. From the sea to the summit it takes about two minutes.
- Small dragons escape large ones into trees and around tight corners. Large ones win by starting higher.
- On trained reflexes an adult can't hold its height by flapping alone, and needs cliffs to start from.

## How a dragon moves

No animation clips exist. A dragon is a body of 27 joints, and the picture shows that same body. In the water, muscles move it and the world pushes back.

In the air and on the ground there are two ways to move, and F7 switches between them. We try both, and keep the one that feels better:

- **Key poses** (the new way, and the default). The path comes first, and [its rules are simple](#flight-on-key-poses). The body then follows the path. It blends a few poses, such as glide, hover, dive and brake, and a wingbeat that is as strong as the path needs. Springs make tail, neck and wing tips follow a little late. On the ground it is the same: the body moves evenly along its way, and steps, hips and back keep time with it. The poses are in `ontology/data/dragon/poses.jsonld`.
- **Trained reflexes** (the first way). Muscles hold every wing against the air, and a small neural network moves them. It is closer to real physics, but it never stops correcting, so it looks restless.

| Measured with 625 kg / 4,900 kg | Key poses | Trained reflexes |
|---|---|---|
| Wings change direction in a glide, times per second | 0 / 0 | 2.3 / 1.5 |
| Shaking of the body in a glide | 0.00 / 0.00 g | 0.45 / 0.34 g |
| A quarter turn in the air takes | 1.1 / 1.7 s | 3.7 / 5.9 s |
| Climb | 9.2 / 10.6 m/s | 1.5 / 0.1 m/s |
| Climb in a burst | 14.3 / 16.4 m/s | 4.8 / 2.3 m/s |
| The nose tips by, when it stops from a run | 5 / 5° | 39 / 22° |
| Stands still after it touches the ground | 2 / 3 s | 2 to 7 / 7 to 13 s |

### Flight on key poses

It should be easy, so the keys say where to go and how fast. The dragon gets there as quickly as something of its size can without looking weightless:

| Key | What the dragon does |
|---|---|
| None | Goes on with what it does. Whoever flies glides with still wings to where the player looks, at 20 m/s as a hatchling and 29 m/s as an adult. Looking up or down changes nothing. Whoever is slower than 10 and 14 m/s, because it has braked or climbed steeply, stands in the air. Both sink slowly, with 1.5 and 2 m/s, so a glide goes 14 m far for each metre. Space holds it up on the spot, and both need [room for two wings](#both-ways) |
| W | Flies where the player looks: 25 m/s as a hatchling, 35 m/s as an adult. Steeply up it is slower, and down it is faster |
| A, D | Turns to that side of the view and glides there. Together with W it bends its way. It always flies nose first, never sideways |
| S | Brakes, stops after about 1.6 s as a hatchling and 2.3 s as an adult, and then flies back. Whoever lets go after a second stands in the air, and after a short tap it glides on |
| Space, Ctrl | Rises and sinks straight up and down. Out of a glide, Space climbs on the way ahead. Ctrl sinks with 11 m/s as a hatchling and 15 m/s as an adult, and lands |
| Shift | 1.4 times as fast, and rises 1.55 times as fast. This costs strength |

The wings show what that would take: deep beats when it hovers or rises, and stillness in a glide and on the way down. So a glide is the best rest, and strength comes back 2.5 times as fast as while it hovers. What the keys mean is in `helm.rs` in `crates/flight/src`, and `soar.rs` moves the dragon.

While nobody steers, with the free camera, after Esc or in another window, the client brakes and lets it stand in the air.

### Flight on trained reflexes

Every tick, at 60 Hz:

1. **The player's wish** ("there", "harder", "land") becomes a velocity that this dragon can reach right now. A dragon that beats its wings flies faster, and nobody is steered into the ground or the water.
2. **The reflexes**, a small neural network, feel the body and the air 30 times a second and choose 15 things, such as stroke, wing angle, how far each wing is open, and the tail.
3. **The muscles** pull towards that. They are weaker the faster they shorten, and tire at more than 40% of their power.
4. **The air** pushes on 8 pieces of each wing, plus body, tail and legs. Each piece has its own airflow from speed, wingbeat and downwash, and it can stall.
5. **The ground** holds planted feet. Legs push the body up and ahead, only as hard as they can and only while a foot has grip.

**The reflexes learned to fly by practice.** Thousands of dragons of all sizes, from 20 kg to 8 t, try to follow wishes, and what works is done more often (PPO, in `crates/trainer`). They are rewarded for following the wish, and pay for wasted work, slipping sideways and jerky movements. Two things are inborn, because practice alone didn't find them well: a balance reflex that keeps the nose on the path in a steep dive, and legs that hang out as brakes for a landing. They can only do what wings can do. If the game needs a force that wings can't make, that is a new cheat and goes in the table.

**One mind for all sizes.** Speeds and times are measured in units that grow with the square root of size. A hatchling and an adult then feel nearly the same air, and only strength differs.

### Both ways

**A dive** on key poses is like that of a falcon. Whoever holds W and looks down steeply rolls over, throws itself down and closes its wings. A hatchling reaches 58 m/s and an adult 82 m/s, and with Shift 70 and 98 m/s. Looking up, letting go of W, Space or S opens the wings and ends the dive. From 60° and full speed that takes a hatchling 1.0 s and 28 m of height, and an adult 1.4 s and 55 m. It keeps the speed for a while.

**Nobody holds it up.** The player steers, and the dragon goes there, into the ground too. It doesn't climb, turn away, stop or pull out by itself. Whoever flies without a player uses `Wary` in `crates/sim/src/developer/wary.rs`, which looks at the land ahead and changes what they want before they send it. An opponent does that, as a careful player would.

**A collision** depends on how fast the dragon goes into something, in units of its own size, so that all ages crash alike. It loses hold of itself from `crashTumbles` on, which is 5.2 units and in `dragon/combat` of the ontology. How long that lasts, how it bounces and when it gets up is in `dragon/crashing`:

| Into it | What happens |
|---|---|
| Ground that one can walk on, up to 5.2 units (21 m/s for an adult) | Its legs catch it, see the landing below |
| Slowly, up to 1.2 units (5 m/s for an adult) | A jolt, and it slides along |
| Harder, up to 5.2 units (21 m/s for an adult) | It bounces off, turns around the part that was hit, and obeys badly for a moment |
| Faster | It loses hold of itself. A limp body with weight in all its parts tumbles, slides and falls for a second or two, drops what it carries, and finds its wings or its feet again |
| A wing against a trunk or a rock | That wing snaps shut, and the dragon goes on |
| Into water | It dives in a few lengths deep, and comes up again |

Dust, clods, chips of stone, leaves or water fly up, the camera is thrown, and hard hits [take health](9-combat.md#what-is-built). The code is `crash.rs` in `crates/flight/src`, and in `crates/rig/src` for what flies up. `tools film` shows it with `skid`, `slam`, `crash`, `wall`, `graze`, `tree` and `plunge`.

**The wings keep clear** of ground, water and cliffs, on key poses. That is only for the eye and never changes where the dragon flies, but for the case below. Every tick it looks at the land beside it, now and a moment later. Close to the ground it leans less and lifts its wings, and beside a cliff it folds the one that has no room. By itself it never leans more than 46° in a turn, or 55° out of a fast dive. Until it touches something, a wing is in the ground or a cliff in less than 1% of the time, and trees don't count. Whoever holds it against a cliff still sees wings in the rock, for 5 to 8% of the time in our test. The code is `room.rs` in `crates/flight/src`, and `cargo run --release -p rig --example wings` measures it all over the island.

**One wing can't hold it up.** To stand in the air, a dragon needs room to beat both wings. Beside a cliff that is about 7 of its sizes, 6 m for a hatchling and 12 m for an adult. Closer than that it tips to the side of the cliff, beats hard with the free wing and drops, and Space doesn't help. Nothing pushes it away from the rock. It catches itself as soon as the player flies on or turns to face the cliff, or where both wings have room again. Who flies along a cliff or lands beside it notices nothing of this. `tools film` shows it with `slip`.

**A landing** on key poses comes down close to where the player began it. It sinks at full speed and catches itself just above the ground. The nose goes up, a few beats against the way it flies take the rest of its speed, and the hind feet touch first. Then it closes its wings. On reflexes it begins with a long, steep glide.

**Whoever flies onto the ground lands on its feet too**, never on its belly. The legs reach out in time, the nose comes up, and the legs give and catch the body. Up to 5.2 units downwards they can do that, and faster is a crash. Whoever is too fast to run skids first: feet braced to the front, with dust and clods behind it, while the wings beat hard against the way it goes. Each stroke brakes. From cruising speed that is about a second and 20 body sizes, 34 m for an adult. Then it runs, and below 4.6 units it walks. Only whoever looks down or glides lands like this. Whoever looks ahead or up runs over a rise in the land without braking and flies on, and whoever skids and looks up takes off again. With open claws only the hind feet run. The code is `alight.rs` in `crates/flight/src`. With a catch in its paw it runs on its hind feet, and takes it into its mouth before it walks.

**On the ground** the legs are not learned. Steps follow the speed like in real animals: walk, trot, gallop. A foot that stands stays where it is. A leap crouches, opens the wings and pushes off with all four legs, or from a run with the hind legs.

**Age shows in how a dragon moves**, on key poses. The young take quick, high steps with a spring in them, hold head and tail up, turn and beat their wings faster, and look around when they stand. This fades as they grow, and adults move calmly and heavily. The numbers are under `TheYouth` in `ontology/data/dragon/poses.jsonld`.

**Age also shows in the shape.** The young have a large head, short horns, neck and tail, and brighter colours. The game blends the hatchling and the adult of `art/dragon` by weight, so that a juvenile and a subadult look as they were made (`young` in `crates/flight/src/anatomy.rs`). Hips, spine, legs and wings are alike at every age, and the bodies that the simulation moves always have the shape of an adult.

**No two dragons look the same.** [Looks](11-looks.md) says in what they differ, and why that changes nothing about how they fly.

## The air

**The air stands still for dragons.** It has no thermals, no lift at cliffs and no gusts, so a dragon goes where the player steers it and nowhere else. Height comes from beating wings, from speed, or from starting high.

There is a wind to look at: clouds drift, waves run, and grass and trees bend with it. Its strength and direction are in `ontology/data/world.jsonld`.

## Body

**Mass is the only growth value.** Wingspan, strength and speed are calculated from it, and health and food needs should be too. Food need grows more slowly than mass (mass to the power 0.75, a well-known biological rule), so large dragons eat more in total but less per kilogram.

**A proposal for the demo.** Burst, [hunger](#hunger) and [water](#water) exist so far. The other needs are [open](7-decisions.md#open).

| Need | What it is | Drained by | Restored by |
|---|---|---|---|
| Health | Injury | Combat, crashes, starving | Rest while fed |
| Burst | Short-term muscle reserve, about a minute | Hard flapping, sprinting, attacks | Gliding or resting |
| Energy | Food and body fat | Everything, especially flapping | Eating. A surplus becomes growth |
| Water | Hydration | Time, exertion, breath | Drinking |

### Hunger

A belly holds 4.5% of the dragon's own weight. That is three sheep or two deer for an adult, and less than half a sheep for a hatchling. It lasts an adult for 35 minutes at rest, and a third of that at full strength. Nobody starves. Below a quarter, strength comes back more slowly, down to 30% of the usual pace.

**Toasted meat is worth 1.5 times as much as raw meat,** and burnt meat half. That is why it pays to use fire, and to stop in time.

**The player flies and the dragon grabs.** While the player holds the key in the air, the claws hang open and the flight stays entirely theirs. Whoever flies low over a sheep gets it: a paw reaches for it, and the body dips by at most one and a half sizes (2.5 m for an adult) and comes back up. On foot the dragon walks to the sheep they look at and strikes with its jaws. The code is `grasp.rs` in `flight`, and the numbers are in `hunt.jsonld` and `needs.jsonld` in `ontology/data/dragon`.

**It eats like a crocodile or a monitor lizard.** They can't chew, so they throw the head forward. For each bite the jaws open wide, the head pushes ahead over the prey, the jaws snap shut and the head jerks back. What it eats only moves while the jaws are open. That takes two to five bites, more for a small dragon. Two more throws take the prey down head first, and a lump slides down the throat. `limp.rs` in `crates/rig/src` lays the prey on the lower jaw and squashes it only where both jaws touch it.

Ideas for later: body heat, genetics and inheritance, disease, a full food web.

### Water

A dragon drinks from the lake and the rivers, at the shore, wading or while it swims. The sea is salty. The player holds the same key as for hunting, and whatever is closer comes first: the water or a sheep. The dragon walks the last steps by itself. A short press is one dip of the head, and whoever walks off, leaps, bites or breathes fire ends it at once. So does a hit.

**It drinks in dips.** The neck comes down from its root, the head follows and the chest leans after it. The throat pumps three to six times with the lips in the water. Then the head comes up, the water runs down the neck, and it goes back to another spot. No two dips are alike. The code is `drink.rs` in `flight` for the motion and in `sim` for finding a place.

Eight seconds with the lips in the water fill an empty dragon, and with the pauses that takes about twice as long. A full drink lasts an adult at rest for 30 minutes. Work and fire use it faster. An empty dial warns the player but has no effect on flight. The values are in `ontology/data/dragon/needs.jsonld` and `drinking.jsonld`.

## Checking the model

These checks belong to the simple power model, which gave the first estimates. The flying dragon is measured with `trainer exam`, and `flight` has tests for its glide, climb, take-off, landing and dive.

| Check | Our model | Published |
|---|---|---|
| Giant pterosaur, 259 kg, 9.6 m span: best glide speed | 24.7 m/s | 24.9 m/s |
| Same animal: speed at slowest sink | 18.7 m/s | 16.3 m/s |
| Heaviest flyer with real air and muscle | about 360 kg, burst only | 200-250 kg, largest known |

Published values: Witton and Habib 2010, [On the Size and Flight Diversity of Giant Pterosaurs](https://pmc.ncbi.nlm.nih.gov/articles/PMC2981443), PLoS ONE.

That study used the same family of formulas (Pennycuick's) as our model. The two speed checks show that we applied the maths correctly, not that the maths matches a living animal. Comparing against measured flights of living birds, such as eagles and albatrosses, is still to do.

**Assumptions behind the tables:** all stages have the same shape. Wing aspect ratio 7.5, flight muscle 25% of body mass, sustained power 40% of burst power, maximum lift coefficient 1.8 for dragons (1.6 for the real-air checks), profile drag 0.014, body drag 0.1. Wingbeat rate and power follow Pennycuick's bird-flight formulas. Tight turn means a 45° bank just above stall speed. The model ignores losses in turning muscle power into thrust, so real climb rates will be lower.
