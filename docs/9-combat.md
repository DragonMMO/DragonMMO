# Combat

*Proposed on 30 December 2026. Nothing here is decided or built.*

**Every hit is a collision between two bodies.** No attack has a damage number of its own. How fast you were, how heavy you are, what you hit with and where you hit decide what happens, for you, for computer-controlled opponents and for other players alike.

So skill is flying well, choosing the moment and hitting the right place. There is nothing to roll and nothing to out-level.

## What a fight is like

1. **High up.** Height is speed, and speed is harm. Whoever starts higher chooses when it begins.
2. **The pass.** One dives, the other turns in, dodges or meets the strike. It takes a second.
3. **Close.** Both give up speed and turn around each other, with jaws, claws and tail.
4. **The lock.** Claws take hold, and both fall, spinning. Let go too early and you gain nothing. Let go too late and you hit the ground.
5. **The end.** One can't stay in the air any more, gives up, or gets away. Killing is possible, but not the usual end.

## What the tests say

A throwaway program let two dragons fight with our real flight code: 96 fights of a minute for each number, with simple pilots that see a quarter of a second late. An encounter is a moment with the jaws of one within 1.2 sizes of the other's skin and turned towards it (2 m for an adult). Moments less than 2 s apart count as one. The range is for starting behind the other one and for starting face to face.

| Encounters in a minute, bodies push each other apart | Two adults | Half-grown against adult | Hatchling against adult |
|---|---|---|---|
| Both always at full speed | 1.0 to 3.3 | 0.7 to 1.1 | 0.9 to 1.6 |
| **Both give up speed to come round** | **5.0 to 5.4** | **9.5 to 10.1** | **7.0 to 8.9** |
| The same, with wings that hold twice as much in turns | 5.3 to 6.1 | 7.4 to 8.3 | 7.2 to 8.8 |

- **These numbers are older than our flight.** On 2026-12-30 it got simpler, can hover and turns about twice as fast. Measure them again before you build on them.
- **Our flight is ready for this.** Knowing when to give up speed makes the fight, and that is a skill anyone can learn. Stronger turns add next to nothing, so we don't need another cheat.
- **Bodies have to push each other away.** Without that, two adults end up flying inside each other, 1 to 9 m apart. With it, they still touch for 13 to 15 s of a minute, so close fights need ways to break apart: snap, tail, gust.
- **Small ones get more chances.** Between a hatchling and an adult, the hatchling gets 6 to 8 of them in a minute and the adult 1 to 2. So large ones need what reaches wide: breath, tail and gust.
- **Adults can leave a fight.** In 64 tries for each pair, nobody caught an equal or larger dragon that flew away at full power. But an adult caught a fleeing hatchling in 4 to 5 of 10 tries, so the young need forests, caves and water to hide.

| Also tested | Result |
|---|---|
| A knock of 10 m/s from the side | On its path again after 1.2 s, 1 m lower |
| A knock so hard that muscles let go for 1.2 s | The jointed body tumbles by 130 to 310°, and flies again 1 to 2 s later. The height it costs depends on the spin, up to 34 m |
| Two adults locked by the claws for 5 s | They turn 1.6 times around each other and fall 91 m. Both need 50 to 70 m more to fly again |
| Every part of one dragon against every part of another | 0.002 ms |
| Turning around with wings that hold twice as much | An adult needs 3.2 s instead of 5.9 s, a hatchling 2.0 s instead of 3.9 s. Kept as an option if close fights feel slow |

**Not tested:** whether it is fun for people, who wins (the two pilots are not quite equal), fights near the ground and between trees, and what the new effects cost on the graphics card. Pushing apart was a rough stand-in.

## Skills

Everything draws on two reserves that exist: **strength** (burst) and **fuel** for the breath. Lengths of time grow with size, as in all our motion, so the young strike faster and adults harder.

| Skill | What it does | What good players do with it |
|---|---|---|
| **Speed** | Fast is hard to hit and hits hard. Slow turns tightly | Give it up at the right moment, and still have height left to get it back |
| **Snap** | One hard wingbeat throws the body 8 to 10 m/s to a side, up or down | Leave when the strike can't follow any more. Nobody is ever untouchable: you have to be somewhere else |
| **Roll** | Turns the belly up, or the armoured back to the blow | Meet an attack from above with your claws |
| **Strike** | Winds up for about half a second, then lands. It can be held back, or broken off early | Feint, and hit when the limb is fastest |
| **Clash** | Two strikes that meet stop each other. The heavier and faster one wins | Beat a stronger opponent by timing |
| **Aim** | You look at the part that you want to hit | Wings to bring it down, neck to finish it |

**Help with aiming is small.** A limb corrects by at most one size of the dragon (1.7 m for an adult) in the last moment. It never moves the body, as the small dip over a sheep does. Hunting should be easy, and fighting should be earned.

### Abilities

The same key does what fits the situation, so six keys give many moves:

| | At speed | Close and slow | On the ground | What it risks |
|---|---|---|---|---|
| **Bite** | Rips in passing | Takes hold and shakes | Lunge | Your head is in front |
| **Claws** | Rakes from above. The dive strike is the hardest hit there is | Takes hold: the lock | Swipe, pin down | Hanging legs brake you |
| **Tail** | Swats whoever chases you | Swings you around | Sweeps half a circle | You look away |
| **Breath** | A line of fire along your path | Straight into the face | Fire between you and them | Fuel for 7 s |
| **Wings** | Snap | A gust that throws back the small, blows out flames and raises dust | Gust, or a leap | Strength |
| **Body** | Ram | Pushes the other into rock and trees | Slam from the air | Hurts you too |

**Later, more to choose from.** Each of the first four gets two or three forms, of which you carry one: for breath a long jet, single bursts, or burning liquid that sticks to the ground. That makes different fighters without making anyone stronger.

## Damage

**One rule for everything:** harm = energy of the blow for each kilogram of the victim × how sharp the weapon is × how soft the place is. It also covers trees, cliffs, the ground, and one who is thrown against another.

| Closing speed | Attacker | Victim | Joules per kilogram |
|---|---|---|---|
| 20 m/s | Adult | Adult | 100 |
| 45 m/s, out of a dive | Adult | Adult | 510 |
| 20 m/s | Hatchling | Adult | 23 |
| 45 m/s, out of a dive | Hatchling | Adult | 110 |
| 20 m/s | Adult | Hatchling | 180 |

So a hatchling that dives well hits an adult as hard as another adult does in passing. A bite adds the work of the jaws.

**A hurt part works worse.** That is the damage. Most of it needs no bar on the screen:

| Part | What it changes |
|---|---|
| Wing | Less lift and push on that side, so it sinks and pulls to one side. The skin tears in 8 pieces. **An adult needs 38% of its wing strength to hold its height**, and below that it has to come down |
| Chest | Strength runs out sooner |
| Neck and head | Slower strikes, a breath that sputters |
| Leg | Limps, holds on weakly |
| Tail | Turns more slowly |

- **Blood is life.** Deep wounds bleed. Little of it left makes a dragon weak, none kills it. Bleeding stops with rest, and wounds close while it is fed.
- **Fire** heats skin and burns holes into wings. Whoever burns can dive into the water.
- **Scars stay.** Every dragon shows what it has been through.

### How a body takes a hit

| Blow | What happens |
|---|---|
| Light | The struck joint gives way, and its spring brings it back |
| Hard | The path bends as well, by the same push that the attacker feels |
| Stunning | Muscles let go for 0.5 to 2.5 s. The jointed body falls freely, then catches itself |

All three exist in `flight`. Two things are missing: on key poses, a dragon ignores being spun around, and dragons fly through each other.

## What it looks like

| Moment | What one sees and hears |
|---|---|
| Strike | The whole body winds up: neck back, wings raised, jaws open |
| Hit | Skin ripples, scales fly, blood sprays along the blow. Both bodies stop in the picture for 50 to 80 ms and then catch up. The simulation never stops |
| Wounds | Cuts, bites, burns and bruises exactly where they happened, wet at first, then dry, then scars. Water washes blood off |
| Wings | Real holes with frayed edges. Sun and fire shine through, and the torn skin flutters |
| Fire | Glowing edges on burnt skin, smoke trailing behind |
| Lock | Two bodies whirl around each other, wings dragged by the air |
| Ground | Dust rings, torn turf, spray, and small trees that break |
| Camera | Backs off to hold both in view, and shakes only for blows that you feel. It never takes the aim away |

**You always know where the other one is**, without a marker: your dragon turns its head to whoever threatens it, and you hear wings from the right direction.

**How wounds are drawn.** The simulation keeps a list of at most 32 wounds for each dragon: place, size, depth, kind and age. That is small enough for saves and networks, and everyone sees the same. The renderer paints the list into one picture for each dragon, only when something changes. The left and right side of our model share one texture, so this picture has two layers. The model allows that: apart from the eyes, no place on the skin is used twice on the same side. At 512 pixels, one of them covers 2 cm of the body and 3 cm of the wing, and a dragon needs about 8 MB. Holes have to be cut out of the shadows as well.

**Two fires at once** are drawn already: the nearest one as moving gas, the other as a cheaper jet that looks much the same but doesn't flow around bodies. If a duel needs gas for both, two smaller blocks have to share the time of the one, because on a midrange card it already uses up what is spare, by our estimate.

## Opponents

Most fights are against the computer, so this matters as much as the strikes.

**They play by your rules.** An opponent is a mind that sends the same commands as a player to the same body. It gets no extra health and no turns that you can't fly. Harder ones react sooner, aim better and know more moves.

- **You can read them.** Each strike shows for at least half a second. People react to a simple sight in 0.2 to 0.35 s, which leaves time to act.
- **They think in three steps:** what do I want (home, food, my young), what suits this moment (climb, dive, come round, flee, land), and how do I fly there. The middle step gives each option points, so designers can tune it in a data file.
- **Groups take turns.** One attacks, the others circle and wait for their chance. Nobody strikes from where you can't see or hear it.
- **They want to live.** They break off when it goes badly, and remember who beat them.

One model in different ages and tempers already makes five opponents:

| | Size | How it fights | What beats it |
|---|---|---|---|
| **Flock** | 3 to 5 young | Mobs you from all sides, scatters | Gust, fire, picking one |
| **Harrier** | Half-grown | Hits and climbs away, never stays | Meeting its pass, forests |
| **Stalker** | Grown | Waits high in the sun and dives once | Hearing it, a late snap |
| **Burner** | Grown | Keeps its distance, sets the ground on fire | Getting close, fighting over water |
| **Ruler of the summit** | Large and scarred | All of it, and drags you into the lock | Everything you have learned |

Later, the trainer that taught our reflexes to fly could teach opponents by letting them fight each other. Hand-made minds come first, because they are easier to read and to tune.

## Against other players

- **The simulation decides every hit.** Clients only send what they want: aim, strike, snap.
- **The wind-up hides the delay.** A strike takes longer to land than a message needs to arrive. The attacker's jaws move at once on both screens.
- **The defender is trusted about a snap** that began before the hit, up to 0.15 s back. Being hit after you got away feels worse than missing.
- **Size is not everything.** Small ones turn more tightly, get more chances, and hurt with a dive, but can't always outrun a large one. Whether large ones should gain anything from hunting small ones is open.
- **Every step below has to feel right with F4 on**, which adds 0.1 s each way.

## Building it

**First, two things have to land that are being built now:** hunting, which already brings jaws and paws to a moving target at the right moment, and burning, which decides what fire does to the land. Combat uses both instead of doing it again.

| # | Step | Done when |
|---|---|---|
| 1 | **Duel.** Bodies that push each other, bite, snap, knocks and tumbling, and one opponent that fights back. Plain looks | People who didn't build it ask for another round. In a headless test, two equal pilots meet at least 5 times a minute, and an adult that flees from an adult gets away |
| 2 | **Harm.** Parts, wounds, blood, giving up. Saved | A dragon with a torn wing has to land, and one sees why without a bar |
| 3 | **Looks.** Wounds and holes, effects of hits, camera, sounds | It holds the frame budget with two dragons and two fires |
| 4 | **All abilities.** Claws and the lock, tail, gust, fire that hurts | Each one wins some fights and none wins most of them |
| 5 | **Opponents.** The five above, groups, territories | One can tell who it is by how it flies |
| 6 | **Players.** Two clients over a network | A fight at 0.1 s delay feels like one without |

Step 1 is the one that counts. If it isn't fun in grey, wounds won't save it.

### Where it goes

| Part | Home |
|---|---|
| Strikes, snap, knocks, the lock | `flight/src/strike.rs`, on top of `grasp.rs`. A small hook in `soar.rs` for spin |
| Who hits whom, harm, wounds, bleeding | `sim/src/systems/`, `ontology/data/combat.jsonld` |
| Minds of opponents | `sim/src/systems/`, `ontology/data/minds.jsonld` |
| Messages | `protocol/src/combat.rs`: strike and snap as commands, wounds and hits in snapshots |
| Wounds, holes, effects | `render/src/wounds.rs`, `render/src/effects.rs` |

- **No physics library.** Ten capsules for each body and our own solver are enough, also for the lock.
- **One new cheat** for the [list](2-flight-and-biology.md#the-cheats): a snap is stronger than a real wingbeat.
- **Every fight can be replayed** from its commands, for tests and for balancing: thousands of fights between two minds show which ability is too strong.

## To decide

| Question | Suggestion |
|---|---|
| How much blood? | Wounds, blood and scars as in a wildlife film. Nothing is cut off |
| What ends a fight? | Usually giving up or getting away. Death is possible |
| How much help with aiming? | As above: the last metre or two, never the path |
| May wings push others with air? | Only as an ability, at short range. Weather still pushes nobody. Without it, the tail does that job |
| Which keys? | Left button bite, right button claws and hunting, Q tail, E breath, Ctrl with a direction snap, Alt look around. But Ctrl goes down in flight now, so the snap needs another key. Breath and looking around would move there from the mouse buttons, and hunting and dropping from E and Q |
| What does dying cost? | Open, together with the [nest](7-decisions.md#open) |

## Risks

| Risk | What we do about it |
|---|---|
| Fights in the air become a tangle, or confusing | Step 1 answers this before any art is made |
| Physics makes hits feel random | Few outcomes, clear limits, the same blow always gives the same result |
| Opponents feel unfair | Same body, same rules, visible wind-up, one attacker at a time |
| Too much on the screen at once | Effects have a shared budget, and the nearest fight gets it |
| Claws slip while two hold each other, by 0.7 m in the test | Tighter grip in the solver, and paws that reach for the hold in the picture |
