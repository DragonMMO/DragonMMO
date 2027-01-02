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
| **Bite**, left button | 15, every 1.4 s | The head draws back, which everybody can see, and darts out. Reaches about 3 sizes of the dragon, 5 m for an adult. The jaws go to whoever is close to where you look, or else right in front of you |
| **[Claws](#claws)**, key 2 | A swipe 5, every second. A rake from the back of another dragon 25. Both leave a [wound that bleeds](#fire-and-blood), for up to 4 and 12 more | One front paw goes up and cuts across, and the other one the next time. Faster than a bite, but it reaches only about 2 sizes, 3.5 m for an adult, and costs 3% of your strength |
| **Fire breath**, right button | 5 a second, and 2.5 a second while the other one burns, for 4 s | Reaches farther than jaws, and uses up fuel. It stops at the body that it hits, which burns there. Water puts out the flames |
| **[Grab](#grabbing-another-dragon)**, hold E | None by itself, but its bites can't miss | Claws take hold of a dragon that is close, in the air and on the ground. From behind you hang on its back, and face to face you wrestle |
| **Fireball**, hold 1 and let go | A full one does 40 to whom it hits, and up to 25 to everybody near its flames. The next one can begin 6 s later | The head draws back while a ball of fire grows between the jaws. After 1.5 s it is full, and you can hold it. Let go, and the head darts forward and throws it. Before 0.6 s it is too small, and goes out. The young are quicker. It bursts on whatever it hits, or in the air after 4 s. A full one takes a third of the fire charge, and holding it takes 3% more each second. When nothing is left, it flies by itself |

- **Everybody has 100 health**, large or small.
- **Weight counts, within limits.** A bite does the square root of the ratio of both weights, but at least 0.4 times and at most 2.5 times its damage. So three bites to the body are enough for an adult to beat a hatchling, and a hatchling needs 17 to beat an adult.
- **Where you hit counts:** head × 1.5, body and neck × 1, wings × 0.75, tail × 0.5. That goes for bites, claws and the breath.
- **Dodge** with Q. One hard wingbeat throws you in the direction of A, D, Space, Ctrl or S, which is back. With no direction held, you dodge upward. To a side an adult gets 9 m away and rolls over once on the way, with its wings closed. Then they open and catch the air, and you fly on as you did before. The camera follows a moment later, and [the wind](3-rendering.md#the-wind-of-a-dodge) shows where you were. Close to the ground a dodge to a side goes over a higher arc, so no wing cuts into it. Down takes you 5 sizes deeper, so look first. For its first third of a second no jaws catch you. An adult's bite takes 0.6 s from the first sign until it lands, so dodge in the second half of that. Too early and it still gets you. It costs 5% of your strength and needs 1.3 s until the next one. It doesn't help against fire. All of these times are shorter for the young.
- **A fireball goes where you look:** to what is right above your dragon in the picture, which is about where it flies. While Left Alt looks at an opponent, it goes there.
  - **While you charge it, you see where it will go.** An open ring shows where it bursts and fills as the ball grows. Dots show the arc on which it will really fly there. The part behind your own dragon is hidden.
  - **If your target moves, a small circle shows where to aim,** ahead of it. Bring the ring there. It turns amber when the ball will hit, if the other one flies straight on. Whoever turns can still get out of the way.
  - **Nobody aims for you**, and the ball never turns on its way.
- **A fireball keeps the speed of your dragon,** so you can throw it from a dive to make it faster. It sets land and trees on fire, turns water to steam, hurts and toasts sheep, and never hurts whoever threw it.
- **Fire doesn't go through anybody.** Each drop of the breath flies until it hits a body, a neck, a tail or the skin of a wing. Most drops stick there and burn, and the others glance off and fall. So a wing in front of the body shields it. How much a breath hurts depends on how many of its drops hit.
- **A dragon burns where it was hit.** From there the flames creep on to the parts next to it, and stream away with the air. They go out after 4 s or in water, and leave soot on the skin for about a minute. Whoever catches fire cries out and flinches, and both dragons feel the jet land. A fireball does the same to whoever is near its flames.
- **Bites, swipes and fire never change where anybody flies.** The part that is hit flinches, and that is only for the eye. Only claws that hold on do that, and the kick at the end of a rake.
- **Bodies glide apart** when they touch, softly and without harm. Two that hold each other slide along each other's skin. In 96 fights, two of them were clearly inside each other for 0.2% of the time, nearly always while one holds the other.
- **Flying into something hurts** from 5 units on (21 m/s for an adult), and takes 45 health at 20 units, and up to 56 in the fastest dive. Water does 0.4 of that. It never takes the last 10, so nobody loses a fight to a tree.
- **With no health left you give up.** For 20 s nobody can hurt you and you can't bite. Then you go on with half of it. Without a fight, health comes back after 15 s, all of it within a minute.
- **On the screen** ten red scales above the [hotbar](8-style.md#ui) show your health, and a thin line above the opponent shows theirs. Each scale holds 10 health, so a 15-point bite takes one and a half scales. Yours are only there while you fight or are hurt. What a hit took stays amber for a moment. Bite, claws and dodge have a slot on the hotbar, which fills up while they rest. The dodge gets an amber edge when somebody is about to bite or strike you, and bite and claws when somebody is in front of you and close.

All numbers are in `ontology/data/dragon/combat.jsonld`. F8 changes them while the game runs.

### Fire and blood

Burning and bleeding go on for a while after a hit. Both are [effects](15-effects.md), and [this page](site/effects.html) has all of them with their numbers.

- **A cut from claws bleeds for 10 s** and takes 4 health in that time. Each new cut adds to it and begins the time anew, up to three times as much. A rake does that at once. Before there was blood, a swipe did 7 and a rake 35. The cuts are smaller now, so fights last as long as they did.
- **Whoever lands and keeps still stops it four times as fast.** So to fight on, to flee or to rest is a choice. Water doesn't help, as it does against fire.
- **A symbol above the hotbar says that you bleed,** how much, and how long still. Nobody sees blood on the skin yet.
- **Neither hurts somebody who has given up.**
- **A heavier dragon leaves larger wounds,** and hotter flames, as with any other hit.

### Claws

Key 2 uses the front paws. What they do depends on where you are:

| | A swipe | A rake |
|---|---|---|
| When | Always, but on somebody's back: on the ground, in the air, and face to face in a hold | While you hang on the back of another dragon |
| What it looks like | The chest turns away and one paw goes up. Then the whole body comes around, and the paw cuts across. The wings beat with it and the tail swings against it | You rear up with both paws and both wings high, tear down its back, and kick yourself off. It cries out and goes down under the kick |
| Damage, between equals | 5, and 4 more from bleeding | 25, and 12 more from bleeding |
| Costs | 3% of your strength | **25% of your strength, and the hold ends** |
| Lands after, for an adult | 0.4 s | 0.6 s |

- **A rake is how a ride should end.** Hanging on costs strength all the time, and with less than 25% left, claws can't do it any more. So bite for as long as you dare, and rake before it is too late. Between equals that is after 5 to 6 s, and earlier if the other one throws itself about.
- **Once your paws are up, the rake comes,** even if you let go of E. Nothing drains you while it lasts. But whoever has just enough strength for it can still be thrown off by a dodge before the claws come down.
- **Whoever carries somebody on its back can't use its claws,** just as it can't bite. A dodge is the answer to that.
- **Claws and jaws take turns.** If both keys are down, a bite follows a swipe, and so on.
- A dodge slips away from a swipe as it does from a bite. Claws don't work under water, or with prey in the paws.
- **The marks on the skin are a placeholder.** They fade after a while. A damage system that changes how a dragon looks and moves is planned, and will replace them.

### Grabbing another dragon

Hold E close to another dragon, and let go to get away. Nothing on the screen says when you are close enough, and nothing steers you there: in the air your chest has to come within 2 sizes of its skin, 3.6 m for an adult. On the ground your dragon leaps the last 6 m. If an opponent and a sheep are both close, the opponent comes first.

| Between equals | From behind | Face to face |
|---|---|---|
| What it looks like | You hang on its back with all claws. In the air you beat your wings above its own, and on the ground you stand up behind it. A small one sits on a big one | In the air both rear up, claw in claw, and whirl around each other while they fall. On the ground they rear up and push each other to and fro |
| Who moves | The other one flies or walks on, slower and lower, and you pull at it | Both pull, and the heavier one counts for more |
| Bites | Yours come as fast as jaws move, every 0.6 s, can't miss, and cost no strength. Each does 0.4 of the damage. The other one can't bite you | Both bite as always, and can't miss |
| [Claws](#claws) | Yours rake it once, with both paws, and end the hold. The other one can't use its own | Both swipe as always, and can't miss |
| What it costs | **13% of your strength each second.** With none left, you fall off | Nothing, but it ends after 6 s |
| Getting free, with a dodge | Each one costs the rider 14% of its strength | Each one tears a third of the hold, so three are enough, and two after a while |

- **Bigger dragons need less strength to hold on.** What a hold from behind costs goes with the square root of the ratio of both weights, between 0.4 and 2.5 times, just as the damage of bites does:

| Who holds whom | Strength for each second | So it can hold on for |
|---|---|---|
| An adult a hatchling | 5% | 19 s |
| An adult a half-grown one of half its weight | 9% | 11 s |
| Equals | 13% | 8 s |
| A half-grown one an adult of twice its weight | 18% | 5 s |
| One with a fifth of its weight an adult | 29% | 3 s |

- **Weight decides who moves whom.** Face to face, both whirl around their common centre of weight, so a big one swings a small one around itself. A heavy rider drags a small one along, and an adult hardly feels a hatchling.
- **There is always a way out.** Whoever got free can't be grabbed for 2.5 s, and whoever let go can't grab for 3 s. A dodge just before the claws close avoids them, as it avoids jaws. Below 15% of your strength you can't grab anybody.
- **Two that fall don't stop by themselves.** When they touch the land, they part, and each hits it with the speed that it has. So let go in time.
- Fire works in a hold, but there is no fireball.
- **The camera** goes to the side on which the sun shines, so your own back doesn't hide everything, and farther back if the other one is bigger.

Two that hold each other are the only place in which one body moves another one. That fits the [rule below](#what-could-come-next) for play over a network, because the server moves both, and a hold only begins and ends once.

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

An opponent is a mind that sends the same commands as a player to the same body. It gets no extra health and no turns that you can't fly, and it sees everything 0.27 s late. It swipes when you are close and its jaws rest. It grabs too, more often from behind than face to face, rakes your back before its strength runs out, and throws itself about when somebody holds it. It can't breathe fire or throw fireballs yet. How it thinks is in `ontology/data/dragon/minds.jsonld`.

`O` calls one, as heavy as you, to where you look, and `L` sends it away. Both keys are for testing, so only builds with the feature `developer` have them. It shows itself for a moment before it attacks. An amber arrow says where it is while you can't see it, and Left Alt looks there.

### What fights look like in numbers

`cargo run --release -p tools -- duels` lets opponents fight each other 48 times for each pair, for at most 150 s:

| Who | Length on average | Won by the first, by the second |
|---|---|---|
| Two adults | 34 s | 25, 23 |
| Two half-grown ones | 26 s | 23, 25 |
| Two hatchlings | 26 s | 23, 25 |
| Half-grown against adult | 29 s | 3, 45 |
| Hatchling against adult | 22 s | 0, 48 |

- Between equals, about half of the bites land.
- Two adults grab each other about four times a minute, for 2 s on average. A quarter of that is from behind.
- Swipes and rakes do between a quarter and a third of all harm. Without them, fights between equals took 38 to 45 s. If that is too short now, `dragon:TheClawing` in `ontology/data/dragon/combat.jsonld` has their damage.
- Young ones rake each other twice a minute, and adults once in two minutes.
- An adult that wants to leave a fight with an equal one gets away.
- **A hatchling has no chance against an adult** if both fight equally well. Whether that is right is a [question](#to-decide).

## What could come next

Suggestions, in this order. None of them is decided.

| # | Step | Why |
|---|---|---|
| 1 | **The tail.** Weak, but reaches behind you | Each attack should have its own moment. It needs the same few numbers as the bite |
| 2 | **Opponents with character:** a flock of young ones, one that hits and flees, one that breathes fire | Most fights are against the computer |
| 3 | **A damage system:** wounds that show and stay, and what they do to a dragon | Claws leave marks and tear off scales, but only as a placeholder, and a bite leaves nothing behind |
| 4 | **Two clients over a network** | Everything above has to feel right with 0.1 s delay. F4 shows that in one client |

**Against other players** the server decides every hit, and clients only send what they want: bite, swipe, dodge, grab, breathe. The bite shows for 0.6 s before it lands, which hides the delay. The state of a fight is about 40 bytes for each dragon, and 55 in a hold, out of 390 for everything about it. So a snapshot of 128 dragons has 50 kB, 60 times a second. That has to shrink before there can be so many players, and it has nothing to do with combat.

## To decide

| Question | How it is now, or a suggestion |
|---|---|
| Does the loser die? What does that cost? | Nobody dies now. Open, together with the [nest](7-decisions.md#open) |
| Should a hatchling be able to beat an adult? | Not now. Lowering `weightCounts` and `weightMost`, and raising `weightLeast`, changes that |
| Is a dodge that nobody can bite right? | Yes, because wings are so wide that a jump aside alone never avoids a bite. We tried that |
| Should wounds bleed this much, and is resting worth it? | A guess. Opponents don't rest because of it |
| Should fire hurt this much? | A guess. No opponent uses it, so it is not measured |
| Which slot for the tail? | 3 on the hotbar, which is empty |
| How much should a rake do, and cost? | 25 health and 12 more from bleeding, and 25% of the strength. That is a bit more than two bites. Both are guesses, `rakeDamage` and `rakeCosts` of `dragon:TheClawing` in `ontology/data/dragon/combat.jsonld` |
| How long should a hold last, and how much should it hurt? | From behind, an equal takes about three quarters of the health of the other one before its strength is gone if that one does nothing, and less than half if it dodges as often as it can. A guess, `dragon:TheGrappling` in `ontology/data/dragon/combat.jsonld` |
| Should a dodge out of a hold cost anything more? | It costs the usual 5% of strength |
| Should it cost strength to hold somebody face to face? | Not now, because both hold on |
| How much harm does a fireball do? | A full one as much as nearly three bites if it hits, because it takes 7.5 s from one to the next, and whoever turns can avoid it. A guess, made before a ring showed where to aim, so it may be too much now. No opponent throws any, so it is not measured |
| How long should it take to charge one, and to wait for the next? | 1.5 s and 6 s. Both are guesses, `ballFillsSeconds` and `ballAgainSeconds` in the same file |

## Where it is

| Part | Home |
|---|---|
| How a body bites, dodges and flinches | `flight/src/strike.rs`, `flight/src/dodge.rs` |
| The wind of a dodge, and how the camera feels it | `rig/src/gust.rs`, `render/src/trails.rs`, `client/src/eye.rs` |
| How paws swipe and rake, and what the body does with that | `flight/src/rake.rs` |
| Marks of claws on the skin, a placeholder | `rig/src/wounds.rs`, `tear` in `render/src/shaders/dragon.wgsl` |
| How two bodies hold each other, and who holds whom | the systems `clinch` and `wrestle`, with `flight/src/grapple.rs` and `sim/src/grapple.rs` |
| Jolts and dust when they do | `rig/src/clash.rs` |
| Who hits whom, damage, health | the systems `aim`, `meet` and `scorch`, with `sim/src/combat.rs` and `ontology/data/dragon/combat.jsonld` |
| Burning, bleeding and whatever else goes on for a while | the system `endure`, with `sim/src/effects.rs` and `ontology/data/effects` |
| Fire on dragons: whom the drops hit, how a body burns, how it looks | `flight/src/hide.rs`, `sim/src/splash.rs`, `rig/src/scorch.rs`, `render/src/blaze.rs` and `blazes.wgsl` |
| Balls of fire: how the jaws charge and throw them, how they fly and burst, what burning oil does, how they look | the system `hurl`, with `flight/src/hurl.rs`, `sim/src/fireball.rs`, `sim/src/oil.rs`, `render/src/balls.rs` and `blasts.wgsl` |
| Where a ball goes, and the ring, the dots and the circle that show it | `client/src/throw.rs`, `course` and `meets` in `sim/src/fireball.rs` |
| Minds of opponents | the system `decide`, with `sim/src/minds.rs` and `ontology/data/dragon/minds.jsonld` |
| What others see of a fight | `protocol/src/combat.rs` |
| Health, the arrow, words | `health.rs`, `hotbar.rs`, `arrow.rs` and `duel.rs` in `client/src` |
| Keys, moves in their slots, what works right now, and how that looks | `ontology/data/client`, and `keys.rs`, `abilities.rs` and `hotbar.rs` in `client/src` |
| Tests | `sim/tests/duel.rs`, `sim/tests/grapple.rs`, `sim/tests/dodge.rs`, `sim/tests/fireball.rs`, `sim/tests/scald.rs`, `sim/tests/headless.rs` for crashes, `flight/tests/strike.rs` |
