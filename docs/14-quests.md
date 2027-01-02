# Quests

*Proposed on 2 January 2027. The game has no quests yet, and the demo won't wait for them. This page is how they will work once we want them. The form of the data was [tried in a throwaway copy](#what-was-tried).*

**A quest is an entry in a data file, put together from a few pieces.** Each piece is written once in Rust, and every quest can use it. No code knows a quest by name, so a new quest needs no code. A new *kind* of quest needs one new piece at most, and then all others have it too.

The whole idea is two questions that the game asks for everyone, in each tick: **what just happened**, and **what is true right now**. Every goal is made of these.

Two things stay outside of a quest, so that they can change at any time without touching it: [what it gives](#what-quests-give) and [where it comes from](#where-quests-come-from).

## A small one

```json
{
  "@id": "dragon:Quest_MeadowHunt", "@type": "dragon:Quest",
  "summary": "A hunt that comes back, each time for something else.",
  "called": "What the land gives", "line": "dragon:Line_Wild", "againAfter": 30.0,
  "cast": [{"role": "prey", "creature": ["dragon:Creature_Sheep", "dragon:Creature_Deer"], "livesIn": "dragon:Region_Meadow", "mark": "Area"}],
  "steps": [
    {"tell": "Hunt {prey} in the meadow", "goals": [{"deed": "Eats", "what": {"role": "prey"}}], "then": [{"gifts": [{"reward": "dragon:Reward_SmallHunt"}]}]}
  ]
}
```

Luck picks a sheep or a deer that lives there, and the text says which one. So one entry is many quests.

## One with a choice

```json
{
  "@id": "dragon:Quest_Thief", "@type": "dragon:Quest",
  "summary": "A fight that may end with mercy, which comes back later.",
  "called": "The thief on the ridge", "line": "dragon:Line_Thief",
  "needs": [{"hasDone": "dragon:Quest_Summit"}],
  "cast": [{"role": "thief", "dragonOf": 3000.0, "made": true, "somewhereIn": "dragon:Region_North", "mark": "Area", "ifLost": "Fails"}],
  "anyTime": [{"goals": [{"deed": "Loses"}], "ends": "Failed"}],
  "steps": [
    {"tell": "Find the dragon that steals from your meadow", "goals": [{"when": [{"near": "thief", "within": 150.0}]}]},
    {"tell": "Drive it away", "goals": [{"when": [{"who": "thief", "healthBelow": 0.4}]}]},
    {
      "tell": "It gives in. Finish it, or let it go",
      "goals": [{"deed": "Beats", "what": {"role": "thief"}}], "then": [{"gifts": [{"reward": "dragon:Reward_GreatFight"}], "recalls": ["dragon:Memory_Feared"]}],
      "orElse": [{"goals": [{"when": [{"near": "thief", "beyond": 400.0}]}], "then": [{"recalls": ["dragon:Memory_Spared"]}], "ends": "Done"}]
    }
  ]
}
```

Another quest can need `{"remembers": "dragon:Memory_Spared"}`, and there the thief comes to help you. Neither quest has to know the other one.

## The pieces

| Piece | Says | Example |
|---|---|---|
| **Deed** | What somebody just did | Eats, Burns, Lands, Beats |
| **When** | What has to be true. All that is written counts, and a list means all of them | Near the thief, faster than 25 m/s, at night, hungry, has done another quest |
| **Goal** | A deed, how often or how much, and *when* it counts. Without a deed: how many seconds something must be true | Eat 3 toasted deer at night. Stay within 60 m of the herd for a minute |
| **Step** | What the player reads, its goals, and where it goes from there | Find it, drive it away, decide |
| **Way** | Another way out of a step, with goals of its own | You lose. Time is over. You let it go |
| **Role** | Who or what takes part: a place, a random spot, an animal, a herd or a dragon, found or made for this quest | The thief, the lost lamb, the first gate |
| **Outcome** | What changes then, and if it depends on something, when | Gifts, a medal if it took less than a minute, two more rivals come |
| **Gift** | One thing that a dragon gets. A **reward** is several of them with a name | Anything |
| **Offer** | Where quests come from | Open |
| **Memory** | What a dragon keeps for good, as a mark or a count | Spared the thief, 12 hunts |
| **Line** | Which quests belong together | The thief, the nest, flying well |

Few rules hold it together:

- **Success, failure, time limits and choices are one thing: a way out of a step.** Each has goals, outcomes, and the step where it goes or how the quest ends. Without either, the next step follows, and after the last one the quest is done. Ways in `anyTime` count in all steps.
- **A goal stays met.** What has to be true at the same moment goes into one goal. `unbroken` begins again when it stops being true, for "without landing".
- **All goals count**, or only some with `enough`, or one after the other with `inOrder`.
- **If two ways open in the same tick, the one that is written first wins.**

## What becomes of ideas

These could all be written down:

| Idea | How |
|---|---|
| Hunt, gather, deliver | A deed with `times` or `kilograms`, and a place in its `when` |
| Explore, "three of these five sights" | The deed `Finds`, and `enough` |
| Race through gates, with medals | Goals `inOrder`, and outcomes that ask how long it took |
| Hold out, or be in time | A goal of some seconds, as the way to win or the way to lose |
| Show skill: low and fast, catch it three times without landing | One goal with several conditions, `unbroken` |
| Sneak and watch | A way for "the herd flees" that goes back to a step of waiting |
| Rescue, guard | A role made for it, and what happens if it is lost |
| A strong enemy with phases, or waves without end | Steps that bring new roles, and steps that go back |
| Choices that matter later | Two ways out, and a memory |
| Secrets | It begins with something that nobody would guess, and has no mark |
| Stories and arcs | `hasDone`, or an outcome that opens the next one |
| Something new each day | `againAfter`, roles picked by luck, and an offer that gives three quests out of many |
| A name that precedes you | A memory that counts, and `atLeast` |
| A long way, such as 500 km in all | The deed `Travels`, with `kilometres` |
| Everybody burns the tableland together | `sharedWith` everyone |
| King of the peak, the greatest hunter in ten minutes | `sharedWith` rivals, and `FarthestWins` when the time is over |

These need something else first. Each then adds one deed, one condition or one field, and the rest works with it:

| Idea | Missing |
|---|---|
| Lead or follow somebody over the land | Animals and rivals that go somewhere on purpose |
| Quests for a group | Groups |
| Seasons and festivals | An order from whoever runs the server, because the simulation knows no calendar |
| Talking and answering | Answers on the screen. An answer is a deed like all others |
| Raising young, building, trading | These features themselves |
| Quests made by players in the game | The game would have to check what now only the build checks. [Open](7-decisions.md#open), and nothing here stands in its way |

## What quests give

**Anything.** The engine doesn't know what a gift is. It only puts it on a list, and **the feature that understands it takes it from there**: hunger takes food, growth will take kilograms, looks could take a colour. A list that some systems fill and others empty is how [meals](6-modules.md#the-shape-of-a-gameplay-feature) work already.

So a new gift, whatever it is, is one field with its unit and limits, and a few lines in the feature that it belongs to. The engine, the other gifts and all quests stay as they are. An item, an ability, a title, a nest site, a colour, an effect for ten minutes: each becomes possible on the day when the feature for it exists.

**A reward gives gifts a name**, and can be made of others:

```json
{
  "@id": "dragon:Reward_GreatFight", "@type": "dragon:Reward",
  "summary": "For a fight that somebody will remember.",
  "gifts": [{"grows": 80.0}, {"heals": 0.5}]
},
{
  "@id": "dragon:Reward_SmallHunt", "@type": "dragon:Reward",
  "summary": "One of three, by luck.",
  "gifts": [{"feeds": 0.3}, {"grows": 10.0}, {"reward": "dragon:Reward_GreatFight"}], "picks": 1
}
```

- **One number changes all quests that use it.** If great fights give too much, that is one edit, and not two hundred.
- **A quest can still have gifts of its own**, written right into it, and mix both.
- **Luck picks**, or the dragon does, with `"pickedBy": "Choice"`.
- **Gifts aren't only for quests.** Whatever else should give something, such as a rare animal or an event, puts it on the same list.

## Where quests come from

**This is open, and nothing waits for it.** A quest says only what it `needs`, such as another quest before it. It never says who gives it or how it begins. That is an **offer**, an entry of its own that names quests:

```json
{
  "@id": "dragon:Offer_Ridge", "@type": "dragon:Offer",
  "summary": "Comes by itself in the evening.",
  "quests": ["dragon:Quest_Thief"],
  "begins": [{"when": [{"hourFrom": 19.0, "hourUntil": 23.0}]}]
}
```

`begins` is made of goals, like everything else, so a deed can begin a quest too. An offer can also name somebody who asks, or give a few quests out of many and others later. These were only tried to see that the seam is in the right place. A place, an animal, another dragon, an item, a menu, an event or a person who runs a server can all be offers. One quest can have several, and **changing where quests come from never changes a quest**.

Until that is decided, a menu for developers begins them.

## Alone, together or against each other

A running quest has **sides**, and who is on one side counts together. That is all there is to it:

| `sharedWith` | Sides | Ends when |
|---|---|---|
| `Nobody` | One, with one dragon | It is done or failed |
| `Everyone` | One, with all who take part | They did it together |
| `Rivals` | One for each dragon | The first is done, or time is over and the farthest wins |
| `Group`, later | One for a group. Several groups can be rivals | As above |

So one player alone and a server with 128 use the same code. And quests belong to dragons, not to players, as [the rules](RULES.md) want: a rival dragon could have one too.

## What a thousand quests need

**One file for each line**, `ontology/data/quests/<line>.jsonld`, with its quests and memories. Someone who writes a line touches nobody else's file. Rewards and offers have files of their own.

**One command begins a quest:** `uv run dragon-ontology new quest <name> --line <line>`. With `dragon-ontology watch`, a changed quest is in the running game a moment after you save.

**The build reads all of them as a player would, and refuses:**

- a step that nothing leads to, or that never ends, so nobody gets stuck
- a role, step, creature, place or quest that isn't there, also inside of a text such as `{prey}`
- a goal that asks for something its deed doesn't know, such as how well a place was toasted
- a quest that waits for itself, also in a ring of several, and a reward that contains itself
- a gift that no feature takes
- two quests with the same title
- a memory that nobody makes or nobody asks for
- a role that can be lost without saying what happens then
- the name of a quest anywhere in Rust

**A generated page** of the [site](site/index.html) shows what nobody can keep in mind: each quest as a picture of its steps, which one opens which, what each gives, which ones nobody offers, and for each region and deed how many quests use it. Empty spots show where something is missing.

**Nobody has to play all of them to know that they can end.** A test walks through every way out of every step by itself. Some quests are also played for real, without a window, like the balance runs.

**A change doesn't hurt who is in the middle of it.** If a quest was changed, the step begins again, and if that step is gone, the quest does.

## Where it lives

| Part | Where | What it does |
|---|---|---|
| **The engine** | A new crate `quests` | Gets definitions, deeds and answers to "is this true", and gives back steps and outcomes. It knows no dragon, island or ECS, so it can be tested alone |
| **Deeds** | World state in `sim`, empty at the end of each tick | The systems that know something say it: `grab`, `digest`, `roast`, `burn`, `meet`. A new system `witness` sees the rest from outside: landed, crashed, drank, found a place, beat somebody |
| **Running quests** | World state in `sim` | The sides, their step and how far each goal is |
| **Journal** | A component of a dragon | What it has done, and its memories |
| **Gifts** | World state in `sim`, a list like the deeds | `judge` fills it, and in the next tick the system of each feature takes what it understands |
| **Systems** | At the end of a tick: `witness`, `offer`, `judge`, `stage` | See what happened, begin quests, move them on, bring and take away roles |
| **Messages** | `quest.rs` in `protocol` | What you are asked to do, how far you are, and what is marked. Orders: accept and give up |
| **On screen** | `quests.rs` in `client` | Shows it. It never decides anything |

**Deeds are worth having without quests.** Sounds, statistics, a list of what you have seen, growth and the balance runs all want to know what just happened, and today each of them has to find out by itself. That is why they come first.

## Why not a script for each quest

Scripts would allow anything, and that is their problem. Each has to be written, tested and kept alive, each can stop the game or make two servers disagree, and no program can say whether one ever ends. With pieces, the build knows what a quest asks for, so it can check it, draw it and find all quests that a change touches.

**The way out is always there:** what the pieces can't say becomes a new deed, condition, outcome or gift. That is one field and a few lines of Rust in one place, and it is there for all quests. If a quest needs an `if` that only it has, the idea is probably a feature of its own.

## What was tried

In a copy that is thrown away:

- **25 quests** of nearly all kinds in the first table, with both examples above, went through the checks of the build, which also made Rust types for them. Its generator needs one changed line, for a part of an entry that may be left out.
- **A walker** went through all 44 ways out of their steps, and three quests that were broken on purpose were noticed. It also showed that medals need outcomes with a condition.
- **Rewards and offers were separated from quests afterwards**, for all 25. No goal and no step had to change, and the engine only got a small function that takes rewards apart.
- **The engine is small:** about 125 lines of Rust. One quest together, one against each other, a race with a medal, and rewards by name and by luck came out right.
- **It costs little.** Measured on one thread of a desktop PC that had other work too, with made-up positions, while each dragon also checks once a second which of 1,000 quests can begin:

| 128 dragons with | Milliseconds of a tick |
|---|---|
| 3 quests each | 0.04 |
| 10 quests each | **0.12** |
| 40 quests each | 0.5 |
| All the time there is | 16.7 |

Not tried: deeds, roles and gifts in the real simulation, saves, messages, anything on screen, and whether it is fun.

## How it gets built

Not now. When we want quests, each row is a pull request of its own, and worth having without the next one.

| # | Step | Done when |
|---|---|---|
| 1 | **Deeds.** Systems say what happened | A test hunts, toasts, eats, drinks and fights, and the list says exactly that. Recordings show that nothing else changed |
| 2 | **The engine**, the form of the data, its checks and the walker. Quests for one dragon, with places | Three quests can be finished in a test, and a save in the middle of one goes on |
| 3 | **Gifts and rewards** | A quest feeds and heals, and a third gift is added without touching the engine |
| 4 | **On screen**, and a menu for developers to begin, skip and end a quest | Somebody who knows nothing about it finishes one |
| 5 | **Roles that live**: animals, herds and dragons, found or made | The thief, and a lost lamb |
| 6 | **The command and the page** | Somebody who doesn't know Rust adds a quest |
| 7 | **Offers**, once it is decided where quests come from | No developer has to begin them |
| 8 | **Everyone, rivals, groups and seasons** | The great fire and the king of the peak, with several dragons |

Regions and creatures as data come with [pull request 14](https://github.com/DragonMMO/DragonMMO/pull/14). Steps 1 and 3 and most of step 2 don't need it. The list of conditions in its plan for abilities should be the same as *When* here, in one place.

## To decide

None of these changes the form of a quest, so they can wait.

| Question | Suggestion |
|---|---|
| Where do quests come from, and who asks? | Open, see [above](#where-quests-come-from) |
| How much is on screen? | One line when something begins or goes on, which fades. What is meant has a mark on itself when you are near. One key shows the line again. No list and no arrow |
| What does failing cost? | Nothing but time. It can be tried again |
| How many at once? | As many as you like. Nothing has to be switched on to count |
| What if two want the same sheep? | It counts for whoever does it. Only what was made for a quest belongs to it |
