# Creatures

*A plan of 1 January 2027. Nothing of it is built, and nobody has to follow it before it is in [Decisions](7-decisions.md).*

**A new animal is one data file and one model.** Nobody writes Rust for it, unless it moves or behaves in a way that no other animal does. That is what it takes to have hundreds of them, and still see quickly what lives where, how it behaves and what it is worth.

## Why now

| | Today | With this plan |
|---|---|---|
| Adding an animal | Deer live just like sheep, and adding them changed 54 files, 36 of them Rust | One data file, its art, and a line in the lists of packs and credits |
| How it behaves | Sheep and deer share every number. Trout have code of their own | It names a temperament |
| Where it lives | 19 places, each typed in by hand | A region says who lives there, and a tool finds the places |
| What it is worth | Its weight in meat | A list of rewards |
| Its model | All models are loaded when the game starts | Loaded when such an animal is near |

Trees and rocks already work like this: each is an entry with a model and a number that never changes.

## Five layers

| Layer | What it is | Written as | How many |
|---|---|---|---|
| **Body plan** | Names of the bones, gaits, how it hangs in a paw and goes down a throat: hoofed, fish, later pawed, bird or crawler | Rust | About 10 |
| **Behaviour** | One thing that animals do: graze, watch, flee, stay together, follow a mother, go home | Rust | About 15 |
| **Temperament** | Which behaviours an animal has, and their numbers: a skittish herd, a shy shoal, later an ambusher | Data | 10 to 20 |
| **Creature** | Body plan, temperament, model, sizes, weights, habitat, rewards, voice | Data | Hundreds |
| **Region** | A part of an island, who lives there, and how many | Data | A few for each island |

New animals mostly add to the fourth layer. The first two grow slowly, and each time all animals can use what is new.

## One creature, one file

`ontology/data/creatures/hookhorn.jsonld`. The names of the fields are a proposal:

```json
{
  "@id": "dragon:Creature_Hookhorn", "@type": "dragon:Creature",
  "summary": "A little larger than a sheep, and more of a meal. Lives in small herds in open woods.",
  "bodyPlan": "Hoofed",
  "temperament": "dragon:Temperament_SkittishHerd",
  "model": "hookhorn",
  "forms": [
    { "form": "Male", "weighs": 110.0, "size": 1.25, "walksFaster": 1.0, "runsFaster": 1.0 }
  ],
  "habitat": { "grounds": ["Grass"], "steepest": 0.5, "trees": "Some" },
  "rewards": [ { "gives": "Food", "much": 1.0 } ]
}
```

- **A file for each**, so that two people who add animals never meet in one file. The build reads any file in `ontology/data` already.
- **Forms** are male, female and young. A sheep has all three, and the hookhorn has one until there are more models.
- **Numbers never change.** Saves and messages know an animal by a number. The build gives each new form the next one and keeps them in `ontology/creature-numbers.txt`, as it does for trees. So deer no longer have to stay last in a list.
- **A creature is no list of choices in Rust.** A new one changes only the data, so nothing has to be compiled.
- **The tune panel shows temperaments, not creatures.** It has 1,100 numbers today, and hundreds of animals would add thousands. Creatures are changed in their file, and `dragon-ontology watch` gives that to the running game.

**What the build refuses:** a creature that lives nowhere, young without a mother to follow, a herd that walks faster than it runs, and any code of the game that names a creature. The last one keeps all of this clean for good. `tools creature` refuses a model that lacks a bone of its body plan.

## Behaviour

A temperament has the behaviours whose numbers it writes down, and no others:

```json
{
  "@id": "dragon:Temperament_SkittishHerd", "@type": "dragon:Temperament",
  "summary": "Sees a dragon from afar, runs together, and comes back when it is gone.",
  "grazes": { "grazeSeconds": 5.0, "grazeSecondsMore": 14.0 },
  "watches": { "noticeMetres": 230.0, "watchSeconds": 3.0 },
  "flees": { "fleeMetres": 85.0, "runSpeed": 9.5, "tireSeconds": 16.0 },
  "herds": { "roomMetres": 1.7, "alarmMetres": 45.0 }
}
```

- **What wins is the same for all:** danger, then the fright of others, then what it needs, then habit. So nobody has to set priorities, and players learn to read animals.
- **A behaviour only decides what an animal wants.** Moving is a matter of its own, one way each for ground, water and later air. Sheep are split like that already, into `think` and `walk`.
- **No scripts and no behaviour trees for single animals.** Each would be a small program that somebody has to test, and with hundreds nobody knows any more what they do. If an animal needs something special, that becomes a behaviour that others can have too.

## Maps

Whoever designs a map thinks in regions: "deer are common in these woods, and few sheep on that meadow".

1. **A region** has a place on the map, and a list of creatures with the number of herds of each.
2. **A habitat** says what a creature needs: kinds of ground, height, slope, trees, and how near water is.
3. **`tools herds`** finds places for them that fit, are apart from one another, and can be reached. The same regions always give the same places. It writes a text file that goes into Git, and a picture of the island with everybody on it.

It runs as a tool and not when the game starts, because it has to look at the whole land, and the game only loads what is near. Places can still be set by hand, and the tool stays away from them. The 19 that exist stay as they are.

## Rewards

A creature has a list of rewards, and each names one effect from a short list in Rust. At first there is only **food**, as today: weight, times how much a kilogram is worth, raw or toasted. Everything else waits for a [decision](#to-decide). A new effect is then written once, and every animal can give it.

## Bestiary

**A page for whoever designs the game**, next to the [site](site/index.html) and generated in the same way:

- Every creature with its picture, forms, weight, speed and reward, where it lives, and how many there are in the world.
- How hard it is to catch: its speed beside that of dragons of several ages.
- **What is missing:** young, a voice, simpler shapes, a symbol.
- **A table of regions and roles**, such as easy food, large meal or danger. An empty field is a gap in the map.

**A book for players** can come later. It fills in when you first see, catch or eat something. The text and the picture are there by then, but it needs a menu and a memory in the save, and the game has neither.

## How many animals

There are 184 today. Three hundred kinds with two herds of eight each would be 4,800.

Measured on 1 January 2027 on a desktop PC, with 16 dragons, 83 trout and the flocks of today many times over. Two runs, while other programs were compiling now and then, so these are rough:

| Sheep and deer | A tick, of 16.7 ms | Blending for each picture | Animals in each snapshot |
|---|---|---|---|
| 0, and no trout | 0.4 ms | 0.00 ms | 0 kB |
| 101, as today | 0.7 ms | 0.01 ms | 9 kB |
| 505 | 1.3 to 1.4 ms | 0.05 to 0.08 ms | 31 kB |
| 1,010 | 2.5 to 2.6 ms | 0.3 ms | 57 kB |
| 2,525 | 8.3 to 9.5 ms | 1.6 ms | 138 kB |
| 5,050 | **24 to 27 ms, too slow** | 6 ms | 271 kB, or 16 MB a second |

**So up to about 1,000 animals, nothing has to be done.** Beyond that, five times as many cost ten times as much, because each one goes through all others, twice in a tick, and blending looks for each one in the whole list. What helps, the most useful first:

1. **Look only at one's own herd**, in a list for each. Blending finds the old one by its number.
2. **Think less often when no dragon is near.** Nobody has to decide 60 times a second whether to go on grazing.
3. **Herds sleep** when no dragon can see them, and are only a place and a count until one comes. That helps one player a lot, and a full server little, because there is a dragon everywhere.
4. **Players only get what is near them**, once there is a server.

**Models** take graphics memory: a deer about 6.5 MB, by the size of its files and the room for its bones. Three hundred like that would be 2 GB, as much as the whole game now. So they load when such an animal is near, and go again later. Today they are all loaded at the start.

## Steps

Each is a pull request or a few, and leaves a game that works.

| # | Step | Done when | Waits for |
|---|---|---|---|
| 1 | **Creatures are data.** `Creature` with its forms takes the place of `SheepKind`, and `Herd` that of `Flock`. Sizes move from `protocol` into the data. Sheep and deer become the first entries | `replay` finds no difference to `main`, and the balance runs give the same | |
| 2 | **The bestiary page** | It shows sheep, deer and what they lack | 1 |
| 3 | **Drawing, motion, sound and symbols by list.** One map of models in place of three fields, body plans in `rig`, a voice and a symbol in the data. One command `tools creature <name>` for all models, and [a pack for each](#two-things-to-know) | `tools shots` and `film` give the same pictures. The build refuses code that names a creature | 1, and the open work on graphics, which changes the same files |
| 4 | **Temperaments.** `SheepLife` becomes the first one, made of behaviours | `replay` finds no difference. Deer can get their own with no new code | 1 |
| 5 | **The first new animal**, as a proof | It changes no Rust file. What still got in the way is fixed or written down here | 3, 4 |
| 6 | **Regions and `tools herds`** | A new region is filled from its list. The picture shows it, and a test walks every herd over its land | 4 |
| 7 | **Many animals**, before there are more than 1,000. See [above](#how-many-animals) | 5,000 animals and 16 dragons take at most 4 ms of a tick, and no more graphics memory than those that are near need | 4 |
| 8 | **Fish join.** Trout become a creature with the body plan *fish* and a temperament | A second fish needs no Rust | 3, 4, 7 |

**From step 5 on, anybody can add animals.** Steps 6 to 8 make more of them possible, and can go on beside that.

### Two things to know

- **`replay` compares messages byte by byte.** Steps 1 and 4 keep the message of a sheep as it is, so a difference in play can't hide. Step 8 changes it on purpose, so the recorder has to write both in the old form first.
- **One pack for each creature.** Today the files for the game are in the packs `models` and `textures`, 289 and 340 MB. Each new animal would upload both again, and only one person at a time could do that. The list of packs also has to come from the creatures then, and no longer from Rust.

## Not in this plan

- **Hunters that attack dragons.** They need health and attacks for animals, and a decision about what they are for.
- **Birds**, a body plan and a way to move.
- **Catching fish.** Grabbing something under water is a matter of its own, and after step 8 it works for all fish.
- **Animals that look different from one another.** Dragons have [traits](11-looks.md) for that. Small differences in size and colour would be cheap. More is a project of its own.

## To decide

None of these holds up steps 1 to 4.

| Question | Holds up |
|---|---|
| Which animal comes first? It should have hooves and live in a herd, so that it really needs only data. Goats on the cliffs would suit the demo island | 5 |
| What does an animal give besides food? | Rewards |
| How large may prey be? Nothing limits that today, so a dragon would swallow a bull whole | Large animals |
| Do any animals fight back? | Hunters |
| Is the book for players wanted, and does it show what you haven't found yet? | The book |

## Risks

| Risk | What we do |
|---|---|
| **Art is the slow part.** Code for hundreds of animals doesn't make hundreds of models | Few body plans with the same bones, so that motion, import and checks are there for each new model. New ones begin as a change of shape of one that exists |
| Everything feels the same, because all share a few temperaments | A temperament is cheap to add. Balance runs and play show which animals nobody can tell apart |
| The system is made for cases that never come | Each step moves something that exists. New behaviours come with the first animal that needs them |
| It holds up the demo | The demo needs steps 1 to 5 at most. The rest can wait |
