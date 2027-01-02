# Abilities of creatures

*Proposed on 2 January 2027. Nothing on this page is built yet. What is built is in [Creatures](12-creatures.md).*

**A creature that does something special is put together from pieces, in its data file.** Each piece is written once in Rust, and then every creature can use it, in any mixture. So most new ideas need no code, and one that needs a new piece leaves it there for all others.

Today animals can graze, watch and run away, and nothing else. They can't touch a dragon or change anything about it.

## Three lists

| List | Says | Example |
|---|---|---|
| **Ability** | **When** it happens, which **steps** follow each other, and how long it **rests** | A dragon is near: turn around, rattle, shoot spines, wait 6 s |
| **Effect** | What changes for a dragon, and for how long | 6% less harm and 4% more weight, as long as the shell sits there |
| **Creature** | Its body, how it lives, and which abilities it has | A porcupine |

Two creatures can share an ability, and many abilities can share an effect.

**Food gives effects too.** An animal can name one that you get when you eat it. That answers what animals are good for besides a full belly, with nothing extra to build.

## Three ideas, written down

**A barnacle** that sits on your dragon. It protects you and slows you down:

```json
{
  "@id": "dragon:Ability_Settle",
  "when": {"within": 1.0, "dragonDoes": ["Swims", "Rests"]},
  "steps": [{"step": "Cling", "to": ["Body", "Tail"], "gives": "dragon:Effect_Shell", "shakenOffBy": ["Fire"]}]
},
{
  "@id": "dragon:Effect_Shell",
  "changes": [{"what": "HarmTaken", "times": 0.94}, {"what": "Weight", "plus": 0.04}],
  "mostAtOnce": 6
}
```

**A porcupine** that turns its back and shoots:

```json
{
  "@id": "dragon:Ability_SpineVolley",
  "when": {"within": 12.0},
  "steps": [
    {"step": "Turn", "shows": "Back"},
    {"step": "Warn", "seconds": 0.7, "call": "porcupine/rattle"},
    {"step": "Shoot", "shots": 7, "speed": 24.0, "spread": 16.0, "damage": 1.5}
  ],
  "restSeconds": 6.0
}
```

**A climber** that waits in a tree, jumps at you, scratches, and sails away on its small wings:

```json
{
  "@id": "dragon:Ability_Pounce",
  "when": {"within": 11.0, "from": "Tree"},
  "steps": [
    {"step": "Warn", "seconds": 0.5, "call": "climber/hiss"},
    {"step": "Leap", "speed": 13.0, "glides": true},
    {"step": "Cling", "to": ["Body"], "seconds": 4.0, "damageEach": 0.5, "damage": 1.5, "shakenOffBy": ["Dodge", "Fire"]},
    {"step": "Leap", "speed": 6.0, "glides": true}
  ],
  "restSeconds": 20.0
}
```

If a step fails, the rest doesn't happen: a climber that misses you lands, and climbs up again.

## The pieces

**Steps.** These six are enough for the three above:

| Step | What happens |
|---|---|
| **Warn** | It shows and sounds what is coming, so you can react |
| **Turn** | It turns its front or its back to you |
| **Leap** | It jumps at you, and may glide |
| **Cling** | It holds on to a place on your skin, and hurts you or gives you an effect there |
| **Shoot** | Something flies out of it, and hits whatever is in the way |
| **Strike** | It bites, butts or kicks whoever is close |

Later ones that open up much: **Burst** (a cloud, slime or sparks around it), **Call** (others come to help), **Hide** (it digs in, or looks like a stone), **Carry** (it takes something and runs).

**When.** All that is written has to be true: how near you are, whether you fly, walk, swim or rest, from which side you come, where the animal is, whether you just hurt or grabbed it, the hour, and luck.

**Effects** change one or more of these: harm that you take, harm over time, your weight, how fast your strength, food, water or fire charge go down, and how far animals notice you.

With these, ideas become a few lines each:

| Idea | Pieces |
|---|---|
| A stinking animal, and prey smells you for a minute | Warn, Burst, an effect on how far animals notice you |
| A ram that charges whoever lands on its meadow | Turn, Warn, Leap along the ground, Strike |
| A small fish that cleans your wounds | Cling, an effect that heals |
| Berries or a beetle that fill your fire charge | An effect of eating |
| Wasps that come out when you break their tree | When: their tree burns. Call, Leap, Strike |
| A bird that steals your catch | Leap, and Carry, which is new |

## What keeps it fair

The build refuses whatever breaks these:

- **Everything that hurts warns first**, for at least half a second.
- **Nobody is stuck with anything.** What clings lets go after a while, or names what gets rid of it: a dodge, fire or water.
- **Effects have limits together.** However many shells sit on you, you never take less than half the harm, and never carry more than half your weight.
- **Code knows no creature by name**, as now.
- **A creature can only do what its body can.** A body plan lists its steps, so a barnacle can't leap.

The [bestiary](site/bestiary.html) then says for each creature what it does to you and how to get rid of it, by itself.

## Why not a small program for each creature

That would allow anything. But each one would have to be written, tested, balanced and kept working for itself, and the game slows down with each. With pieces, one test covers all creatures that use a piece, the build can check fairness, and a designer needs no Rust. **The way out is always there:** what the pieces can't do becomes a new step, in one file.

## How it gets built

Each row is a pull request of its own, and worth having without the next one.

| # | Step | Done when |
|---|---|---|
| 1 | **A creature has only the parts that it needs.** A barnacle doesn't graze, and a porcupine doesn't flee. It names its body plan, and fish become creatures like all others instead of a list of their own | Recordings show that all animals still do the same |
| 2 | **Effects**, first from eating. [They are built](15-effects.md) | Deer meat does something that you feel |
| 3 | **Abilities** with Warn, Turn and Shoot | A porcupine defends itself |
| 4 | **Cling** | Barnacles sit on you, others see them there, and fire burns them off |
| 5 | **Leap**, and animals that live in trees | A climber jumps at you |

**Much of it is there already.** Fire knows each point of a dragon's skin and stays there while it moves, which is what clinging needs. Fireballs fly and hit, as spines do. A dragon with a rider flies slower and lower by how heavy that one is, all harm goes through one formula, and a dodge throws off whoever holds on.

**Models and motion are the slow part.** All three need a model and sounds. The porcupine can walk like the others with four legs. The barnacle only opens and closes. The climber is the largest piece: it needs a new body plan that climbs, leaps and glides.

## To decide

| Question | Suggestion |
|---|---|
| Should animals have health? | Only large ones, later. Small ones die in one bite, as now, and nothing above needs more |
| What happens if you grab a porcupine? | Spines hurt your paw, unless fire has burned them off. So it is prey for those who know how |
| Should the screen show effects? | You see the animal on your dragon. A small symbol above the hotbar only for what you can't see, such as a meal |
| May a hatchling be killed by animals? | No. Like trees, they never take the last 10 health |
| Do burning and later bleeding become effects as well? | [Both are](15-effects.md#what-there-is-today) |
