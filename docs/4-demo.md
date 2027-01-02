# Demo

**One dragon, one island, from first glide to ruling the peak.**

This is the current plan, not a contract. Flying and the island exist. Almost everything about needs, fighting and life besides the sheep and deer is [assumed or open](7-decisions.md).

## The experience

You hatch in a cliff cave, 10 m long and 625 kg heavy. You glide down to the shore, catch fish, drink and hide from something much bigger. As you eat, you grow. You get faster and stronger, but also heavier in every turn, so you learn to use cliffs and to save your strength for the climb. As an adult you fly up to the summit and challenge the dragon that owns it.

Growth is sped up so this fits in one or two sittings.

## The island

About 7 km across with a 1,080 m peak, on a map of 8 km. It changes with your size: crossing it takes a hatchling about six minutes and an adult between four and five.

| Area | Why it is there |
|---|---|
| Nest cave in the sea cliffs | Start, rest and save point, with a drop right outside to glide from. Only the young fit in: whoever is longer than roughly 18 m appears in the air in front of it |
| Beach and shallows | Easy food |
| Forest | Cover for small dragons, hard for large ones |
| Rock needles, alone and in crowds | High perches, and gaps to fly through |
| Red tableland and its canyon | A long, deep flight between walls. For now the game starts on its rim, as an adult (`NewDragon` in `ontology/data/world.jsonld`) |
| Fjord | Cliffs on both sides of still water |
| River and lake | Water, grazing herd |
| Sunlit rock slopes | Open ground on the way up, where a large dragon can land and rest |
| Summit | The rival's territory and the goal |

The ocean is the border. Nothing carries you back, and 8 km from the middle of the island the world ends. If you land in the sea, you swim home.

## In the demo

Works today:

- One dragon species, the drake, with every age from hatchling to adult. For now a key changes the age
- Dragons that [all look different](11-looks.md), in shape, colours and patterns
- Flying, gliding, diving, landing, walking and swimming
- Flocks of sheep on the meadows. They graze, look up when a dragon comes near, run from it, and go home when it is gone
- Herds of four to six deer in clearings and open woods. They live like the sheep, are a little bigger, and fill a dragon more
- Goats on the steep slopes of the mountain, which one only catches from the air
- Trout in the lake and the river. They swim in loose groups, hold their place in the current, take things from the surface, jump, and dart away from dragons
- Hunger, and hunting them: snatch them from the ground or out of the air, toast them, eat them in flight
- Drinking in fresh water, with fire charge, stamina, food and water on the hotbar
- A first try at fights: health, a bite, a dodge, claws that hold on, fire that hurts, and opponents that one can call
- A fireball that you charge, and that bursts, burns the land and hurts whoever is near
- Day and night, clouds, and a wind that moves plants and waves but no dragon
- Save and load

Proposed:

- Growth by eating
- Claws and tail, for slots of the hotbar that are empty, and a way to arrange the moves
- A nest where you rest, save and respawn
- Fish as food, and one more kind of AI: a rival dragon that has a home and doesn't wait to be called

## Not in the demo

Multiplayer, more species, genetics, character customisation, quests, crafting, trading, seasons, controller remapping, macOS.

## Build order

Each milestone ends in something you can run, with a test that decides if it is done.

| # | Milestone | Done when |
|---|---|---|
| 0 | **Skeleton.** Crates, window, main loop, commands and snapshots, GPU timers | A box moves by command. The same simulation runs headless with two player-controlled boxes |
| 1 | **Flight toy.** Grey dragon, flat ground, flight model, flight controller, chase camera | People who didn't build it want to keep flying. Flight tests pass |
| 2 | **Island.** Terrain, basic sky and sun, landing | An adult can fly from the beach to the summit, and getting there is fun |
| 3 | **Beauty.** Real dragon model, forest, water, clouds, shadows, upscaling | The fly-through holds 60 fps on the reference PC |
| 4 | **Life.** Growth, needs, abilities, fish, herd, rival, nest, saves | You can play from hatchling to summit |
| 5 | **Polish.** Sound for the new abilities and animals, menus, first-time guidance, bug fixing | A stranger finishes it without help |

**Where we are** is in [Status](../STATUS.md#milestones), and only there.

**After the demo:** a multiplayer proof with a server program and two clients on one island, then more players in steps toward 64-128.

**Working in parallel.** Milestones are goals, not a queue. [Modules](6-modules.md) shows which areas can move at the same time. Milestone 1 is still the most important one: if flying isn't fun, we fix that first.

## Biggest risks

| Risk | What we do about it |
|---|---|
| Realistic flight isn't fun | Prove it at milestone 1, before spending on art. Tune the controller and the cheats, not the physics |
| The dragon model is a big art job, with wings that fold, stretch and grow | Decided early. The first model is in the game and moves by its own physics |
| Fast development PCs hide slow code | The reference PC decides, see [Rendering](3-rendering.md) |
| Engine work eats the game | Build only what the current milestone needs |
