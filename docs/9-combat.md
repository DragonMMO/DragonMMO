# Combat

*Proposed on 30 December 2026, in place of an earlier plan in which every hit was a collision of two bodies. [What is built](#what-is-built) can be played. Nobody has judged yet whether it is fun, and everything else is open.*

**Fights are simple to read and simple to compute.** Everybody has health, and every attack has a fixed damage, a reach and a cooldown. Skill is flying well, coming close at the right moment, and dodging in time. There is nothing to roll.

## Why no physics in hits

In the first version, harm followed from the energy of a collision, and hits knocked dragons off their path or made them tumble. That is gone, for these reasons:

- **Other players are always a little late.** Over a network you see them where they were a moment ago. If a hit throws bodies about, each screen shows another fight. If it only takes health, the server says so, and nobody's flight has to be corrected.
- **It is easier to balance.** One number for each attack, instead of speeds, weights and angles.
- **You can tell why you lost health.**
- **It costs nearly nothing.** Measured on a desktop PC, with 128 dragons that all fight within 60 m of one point:

| | Milliseconds of a tick |
|---|---|
| Hits by collisions, the first version | 1.8 |
| Simple attacks | **0.3** |
| Simple attacks while all 128 breathe fire | **0.6** |
| Everything in the simulation, without and with that fire | 1.4 and 2.9 |
| All the time there is | 16.7 |

So the physics would have fit. The first three reasons count more.

## What is built

| Attack | Damage | How it works |
|---|---|---|
| **Bite**, Q | 15, every 1.4 s | The head draws back, which everybody can see, and darts out. Reaches about 3 sizes of the dragon, 5 m for an adult. The jaws go to whoever is close to where you look, or else right in front of you |
| **Fire breath**, right button | 5 a second, and 2.5 a second while the other one burns, for 4 s | Reaches farther than jaws, and uses up fuel. Water puts out the flames |
| **Fireball**, hold 1 and let go | A full one does 40 to whom it hits, and up to 25 to everybody near its flames. The next one can begin 6 s later | The head draws back while a ball of fire grows between the jaws. After 1.5 s it is full, and you can hold it. Let go, and the head darts forward and throws it. Before 0.6 s it is too small, and goes out. The young are quicker. It bursts on whatever it hits, or in the air after 4 s. A full one takes a third of the fire charge, and holding it takes 3% more each second. When nothing is left, it flies by itself |

- **Everybody has 100 health**, large or small.
- **Weight counts, within limits.** A bite does the square root of the ratio of both weights, but at least 0.4 times and at most 2.5 times its damage. So three bites to the body are enough for an adult to beat a hatchling, and a hatchling needs 17 to beat an adult.
- **Where you hit counts:** head × 1.5, body and neck × 1, wings × 0.75, tail × 0.5.
- **Dodge** with the left mouse button. One hard wingbeat takes you in the direction of A, D, Space or Ctrl. With no direction held, you dodge upward. For its first third of a second no jaws catch you. An adult's bite takes 0.6 s from the first sign until it lands, so dodge in the second half of that. Too early and it still gets you. It costs 5% of your strength and needs 1.3 s until the next one. It doesn't help against fire. All of these times are shorter for the young.
- **A fireball goes where you look:** to what is right above your dragon in the picture, which is about where it flies. While Left Alt looks at an opponent, it goes there. It never turns on its way and nobody aims for you, so a target that moves needs some lead. It keeps the speed of your dragon, so you can throw it from a dive to make it faster. It sets land and trees on fire, turns water to steam, hurts and toasts sheep, and never hurts whoever threw it.
- **A bite never changes where anybody flies.** The bitten part flinches, and that is only for the eye.
- **Bodies glide apart** when they touch, softly and without harm. In 24 fights, two of them were inside each other for 0.05 s in all.
- **Flying into something hurts** from 5 units on (21 m/s for an adult), and takes 45 health at 20 units, a full dive. Water does 0.4 of that. It never takes the last 10, so nobody loses a fight to a tree.
- **With no health left you give up.** For 20 s nobody can hurt you and you can't bite. Then you go on with half of it. Without a fight, health comes back after 15 s, all of it within a minute.
- **On the screen** ten red scales above the [hotbar](8-style.md#ui) show your health, and a thin line above the opponent shows theirs. Each scale holds 10 health, so a 15-point bite takes one and a half scales. Yours are only there while you fight or are hurt. What a hit took stays amber for a moment. Bite and dodge have a slot on the hotbar, which fills up while they rest. The dodge gets an amber edge when somebody is about to bite you, and the bite when somebody is in front of you and close.

All numbers are in `assets/data/combat.ron`, and F5 reads them again.

### A fireball is burning oil

A full ball of an adult is 8 kg of thick oil, about as large as a football. The one that you see around it is burning vapour. How much oil you charged decides everything else, by the laws that engineers use for tanks of fuel that burst. So a longer charge is not just a higher number. They are in `sim/src/oil.rs`, with *m* for the kilograms of oil:

| What | Law | Full, 8 kg | Half, 4 kg | Full of a hatchling, 1 kg |
|---|---|---|---|---|
| How far the flames reach from their middle | 2.9 m × ∛*m* | 5.8 m | 4.6 m | 2.9 m |
| How long they last | 0.9 s × *m*^¼ | 1.5 s | 1.3 s | 0.9 s |
| How they grow | With the cube root of time, for the first third of that | | | |
| Heat on each square metre, *d* metres away | 30% of 40 MJ per kilogram, over a sphere of that size: 0.3 × 40,000 kJ × *m* / (4π*d*²) | 227 kJ at the edge | 180 kJ | 114 kJ |
| Where grass catches fire | At 297 kJ or more | 5.1 m | 3.6 m | 1.8 m |
| Where an adult is safe | Below 87 kJ, where bare skin gets red | 9.4 m | 6.6 m | 3.3 m |

- **Flight.** The jaws give each ball 60 m/s, and the speed of the dragon comes on top, in its own direction. It falls with 9.81 m/s², and the air brakes it with the square of its speed. A large one has more weight for its width, so it keeps its speed for longer. The dragon aims for that, so the ball still goes where you look.
- **Sound** needs a second for 343 m, so you see a burst far away before you hear it and before it shakes the picture.
- **Nobody is thrown.** Burning oil makes heat, but hardly any pressure. That also fits [the rule for hits](#why-no-physics-in-hits).
- **What is not real:** real oil would tear into drops at that speed, so that of a dragon has to be very thick. Its scales stand as much as bare skin, and the damage of each kilojoule above that is only a guess that has to be fun.

The laws for size and time are the model of Martinsen and Marx, as [this comparison](https://www.techscience.com/fhmt/v21n1/54759/html) describes it. The heat for skin is from a table in [a report on flash burns](https://apps.dtic.mil/sti/pdfs/AD1123338.pdf). Grass caught fire at 130 to 300 kJ in [different tests](https://apps.dtic.mil/sti/pdfs/AD0648231.pdf). The upper end is used here, since a meadow is not all dry. Both numbers are from excerpts, and nobody has read these two reports in full.

### Opponents

An opponent is a mind that sends the same commands as a player to the same body. It gets no extra health and no turns that you can't fly, and it sees everything 0.27 s late. It can't breathe fire or throw fireballs yet. How it thinks is in `assets/data/minds.ron`.

`O` calls one, as heavy as you, to where you look, and `L` sends it away. It shows itself for a moment before it attacks. An amber arrow says where it is while you can't see it, and Left Alt looks there.

### What fights look like in numbers

`cargo run --release -p tools -- duels` lets opponents fight each other 48 times for each pair, for at most 150 s:

| Who | Length on average | Won by the first, by the second |
|---|---|---|
| Two adults | 65 s | 22, 26 |
| Two half-grown ones | 46 s | 28, 20 |
| Two hatchlings | 50 s | 29, 19 |
| Half-grown against adult | 59 s | 12, 36 |
| Hatchling against adult | 32 s | 0, 48 |

- Between equals, about two fifths of the bites land.
- An adult that wants to leave a fight with an equal one gets away.
- **A hatchling has no chance against an adult** if both fight equally well. Whether that is right is a [question](#to-decide).

## What could come next

Suggestions, in this order. None of them is decided.

| # | Step | Why |
|---|---|---|
| 1 | **Claws and tail.** Claws: less damage than a bite, but faster, or from above. Tail: weak, but reaches behind you | Each attack should have its own moment. Both have the same few numbers as the bite |
| 2 | **Bleeding**, as a second effect that goes on for a while, next to burning. It stops sooner if you rest | Makes running away and resting a choice |
| 3 | **Opponents with character:** a flock of young ones, one that hits and flees, one that breathes fire | Most fights are against the computer |
| 4 | **Looks of a hit:** scales, blood, marks on the skin | A bite moves the bitten part and makes a sound, but leaves nothing behind |
| 5 | **Two clients over a network** | Everything above has to feel right with 0.1 s delay. F4 shows that in one client |

**Against other players** the server decides every hit, and clients only send what they want: bite, dodge, breathe. The bite shows for 0.6 s before it lands, which hides the delay. The state of a fight is about 40 bytes for each dragon, out of 390 for everything about it. So a snapshot of 128 dragons has 50 kB, 60 times a second. That has to shrink before there can be so many players, and it has nothing to do with combat.

## To decide

| Question | How it is now, or a suggestion |
|---|---|
| Does the loser die? What does that cost? | Nobody dies now. Open, together with the [nest](7-decisions.md#open) |
| Should a hatchling be able to beat an adult? | Not now. Raising `limits` and lowering `weight` changes that |
| Is a dodge that nobody can bite right? | Yes, because wings are so wide that a jump aside alone never avoids a bite. We tried that |
| Should fire hurt this much? | A guess. No opponent uses it, so it is not measured |
| Which slots for claws and tail? | 2 and 3 on the hotbar, which are empty |
| Why put dodge on the left mouse button? | It leaves the fingers on A and D free to choose the direction. The moves in their slots are in `keys.rs` |
| How much harm does a fireball do? | A full one as much as nearly three bites if it hits, because it takes 7.5 s from one to the next and is hard to hit with. A guess. No opponent throws any, so it is not measured |
| How long should it take to charge one, and to wait for the next? | 1.5 s and 6 s. Both are guesses, `charges` and `again` in `combat.ron` |

## Where it is

| Part | Home |
|---|---|
| How a body bites, dodges and flinches | `flight/src/strike.rs` |
| Who hits whom, damage, health, burning | `sim/src/combat.rs`, `assets/data/combat.ron` |
| Balls of fire: how the jaws charge and throw them, how they fly and burst, what burning oil does, how they look | `flight/src/hurl.rs`, `sim/src/fireball.rs`, `sim/src/oil.rs`, `render/src/balls.rs` and `blasts.wgsl` |
| Where a ball goes | `client/src/throw.rs` |
| Minds of opponents | `sim/src/minds.rs`, `assets/data/minds.ron` |
| What others see of a fight | `protocol/src/combat.rs` |
| Health, the arrow, words | `health.rs`, `hotbar.rs`, `arrow.rs` and `duel.rs` in `client/src` |
| Keys, moves in their slots, what works right now, and how that looks | `keys.rs`, `abilities.rs` and `hotbar.rs` in `client/src` |
| Tests | `sim/tests/duel.rs`, `sim/tests/dodge.rs`, `sim/tests/fireball.rs`, `sim/tests/headless.rs` for crashes, `flight/tests/strike.rs` |
