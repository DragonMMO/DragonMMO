# Effects

**An effect is something that is on a dragon for a while, and what it does there.** There are four: burning, a wound that bleeds, and what venison and mutton do for whoever ate them. [The page of all effects](site/effects.html) says what each one does, what gives it and what helps against it, and the build writes that page from the data.

**Each effect is an entry in a data file, put together from a few pieces.** Each piece is written once in Rust, and every effect can use it. No code knows an effect by name. So most new ones need no code, and one that needs a new piece leaves it there for all others.

This is about what changes for a dragon. How fire, smoke and dust are drawn is in [Rendering](3-rendering.md).

## What one looks like

**Burning:**

```json
{
  "@id": "dragon:Effect_Burning", "@type": "dragon:Effect",
  "summary": "Oil sticks to the skin and goes on burning. Water puts it out.",
  "lastsSeconds": 4.0, "again": "Renews",
  "makes": ["Burning"],
  "overTime": [{"pool": "Health", "eachSecond": -2.5}],
  "endsWhen": [{"motion": ["Water"]}, {"is": ["Beaten"]}]
}
```

Fire names it in its own numbers, as `"fireGives": [{"effect": "dragon:Effect_Burning", "power": 1.0}]`. The code for fire says `effects.gets(&fire.fire_gives, much)`, and knows nothing else about it.

**A wound that adds up,** and closes sooner if you land and keep still:

```json
{
  "@id": "dragon:Effect_Bleeding", "@type": "dragon:Effect",
  "summary": "Each cut of claws adds to it. Whoever lands and keeps still stops it soon, and whoever goes on fighting doesn't.",
  "lastsSeconds": 10.0, "again": "AddsUp", "atMost": 3.0,
  "makes": ["Bleeding"],
  "overTime": [{"pool": "Health", "eachSecond": -0.4}],
  "endsWhen": [{"is": ["Beaten"]}],
  "passesFaster": [{"whenever": [{"motion": ["Ground"], "measures": [{"of": "Speed", "below": 0.5}]}], "faster": 4.0}]
}
```

**Scales that burn whoever bites them.** This one isn't in the game. It is how a test tries reactions:

```json
{
  "@id": "dragon:Effect_HotScales", "@type": "dragon:Effect",
  "summary": "Whoever bites them catches fire.",
  "lastsSeconds": 60.0, "again": "Renews",
  "reactions": [{"whenSuffers": ["Bites"], "otherGets": [{"effect": "dragon:Effect_Burning", "power": 1.0}]}],
  "reactsAgainSeconds": 2.0
}
```

## The pieces

An effect answers six questions. Only the first one always needs an answer:

| Question | Fields | Says |
|---|---|---|
| **How long, and what if it comes again?** | `lastsSeconds`, `again`, `atMost` | It `Renews`, `AddsUp` until there is most, or `KeepsStronger` |
| **What does it do?** | `overTime` | Gives or takes health, strength, food, water or fire all the time |
| | `changes` | Makes something more or less: harm, weight, hunger, how far animals notice you |
| | `stops` | What you can't do: fire, jaws, claws, dodge |
| **When?** | `onlyWhile` | It does something only then, such as at night. Its time goes on |
| | `endsWhen` | Any of these ends it, and keeps it from beginning |
| | `passesFaster` | Rest closes a wound sooner |
| **How does it get along with others?** | `makes` | What you are because of it, as a tag: Burning, Bleeding, WellFed |
| | `clears`, `keepsOff` | Which tags it takes away when it begins, and which can't come while it is there |
| **What comes after it?** | `whenFull`, `atEnd` | Other effects |
| **What does it do when something happens?** | `reactions`, `reactsAgainSeconds` | When you do or suffer a deed, such as a bite, you or the other one gets effects. Then it rests |

**Tags are what everybody else asks for.** Whoever wants to know asks whether somebody is `Burning`, and never for an effect. Two kinds of fire can both make you that, and water helps against both.

**Conditions are `When`, in [when.ttl](../ontology/schema/when.ttl)**, one list for the whole game. Quests and abilities are meant to use the same one.

**What happened comes from the one list of deeds,** in [deeds.ttl](../ontology/schema/deeds.ttl).

## Few rules hold it together

- **Whoever gives an effect says only which one, and how strong.** That strength is one number, `power`. 1 is what the entry says. Twice the power is twice the harm, and a factor counts twice. It is also how much of a wound has added up, or how many shells sit there: whoever counts them gives the effect once, with that number.
- **Somebody heavier gives more of it,** as with the harm of a bite. So claws that hurt twice as much leave twice the wound. Meat gives as much as it is worth: well done gives most, and raw or burnt less.
- **One system does everything else.** `endure` begins effects, lets them go on and ends them. Nobody else does.
- **Nobody else asks for an effect.** Flight asks how many times as heavy the dragon is, with `effects.times(Changeable::Weight)`. Breath asks whether something stops it, with `effects.stops(Act::Fire)`. So thirty effects and none are the same line of code.
- **Every effect ends by itself.** What should stay is given again in each tick, and lasts 0.2 s. When the cause is gone, the effect ends, and nobody can forget to take it away.
- **Changes only multiply.** So their order never matters, and each says the same on its own as beside others.
- **All of them together have a limit,** one for each thing that can change, in [limits.jsonld](../ontology/data/effects/limits.jsonld). However many shells sit on you, you never take less than half the harm.
- **What follows an effect begins with the next tick.** So no chain of them can hold up the game.
- **No reaction causes another one.** Only what a dragon does itself counts, such as a bite. Catching fire or giving up doesn't, because an effect can cause that too. So two dragons with hot scales both burn after a bite, and that is the end of it.

## What there is today

| Effect | What gives it | Why |
|---|---|---|
| **Burning** | Breath and fireballs | As before |
| **Bleeding** | A swipe of claws, and a rake along the back three times as much | Fighting on or landing to rest becomes a choice. One cut takes 4 points in all, and there are never more than 12 |
| **Venison** | Eating deer | Strength comes back 1.3 times as fast for 4 minutes |
| **Mutton** | Eating sheep | Fire comes back 1.3 times as fast for 4 minutes. Only the last meal counts |

**These are first guesses, and nobody has played with them yet.** Claws cut less deep than before, so that fights last as long as they did.

`keepsOff`, `whenFull`, `atEnd`, `onlyWhile`, `stops`, `reactions` and most of what can change have no effect in the game yet that uses them. Tests try them with made-up ones, in the engine and in real fights.

## What the form can say

All of these fit without a line of Rust. **None is decided**:

| Idea | How |
|---|---|
| Cold that adds up, and then makes stiff. Fire helps | `AddsUp`, `whenFull`, `endsWhen` you are Burning |
| Venom, where only the strongest counts | `KeepsStronger` |
| Salt water makes thirsty | `changes` Thirst |
| A smell that warns prey until you take a bath | `changes` Noticed, `endsWhen` in water |
| Wet skin doesn't burn | `clears` and `keepsOff` Burning |
| A torn wing until you are healed | `endsWhen` health is above 95% |
| A roar that makes afraid, and a friend who helps against it | `keepsOff` Afraid |
| Each bite in a row is stronger | `AddsUp` for 3 s, `changes` HarmDealt |
| Better hunting at night, or while you lie still | `onlyWhile` |
| Shells, for as long as something sits there | Given in each tick, `changes` HarmTaken and Weight |
| Smoke in which nobody breathes fire | `stops` Fire |
| New strength for a moment, and none after it | `atEnd` |
| Courage for whoever beats somebody back with its claws | `reactions` with `whenDoes` and `selfGets` |

These need something new first. Each time it is one name or one field, and then it is there for all:

| Idea | Missing |
|---|---|
| A shield that takes the next 20 points | A pool that harm empties first |
| A curse that jumps to whoever comes close | Giving an effect to others nearby, which abilities can do as soon as there is a reach for it |
| Looking like somebody else, or seeing less | Something the renderer knows, as one more look |
| A sheep that bleeds or is afraid | Animals have no effects yet. The form doesn't know whose they are |

**Not everything that changes a dragon is an effect.** Hunger, growth, being held, and how full a fireball is keep their own state, because they have rules of their own. They can ask for the sums like everyone else.

## How one sees it

What an effect does is for the server, and how it looks and sounds is only for the client. So that is a second, small entry:

```json
{"@id": "dragon:EffectLook_Burning", "@type": "dragon:EffectLook", "summary": "One sees from afar who burns.",
 "looksOf": "dragon:Effect_Burning", "shownAs": "Flames"}
```

- **What one can see on the dragon is shown there,** with `shownAs`. Flames bring what they always had, on the skin and as a sound. Each way to look is written once, and several effects can share it.
- **What nobody can see has a symbol** above the hotbar, as a small dial with a ring for the time that is left, and a number if it has added up. Meals show the animal that you ate. The symbols are drawn by [make.py](../art/symbols/make.py), like those of the creatures.

## Adding something

| You want | You touch |
|---|---|
| **A new effect** | Its entry and its look, and the name in whatever gives it |
| **Something else that gives one** | A field with a list of `Give`, and `effects.gets(...)` where it happens. Attacks have `fireGives`, `biteGives`, `clawGives` and `rakeGives`, and creatures have `eaterGets` |
| **A new tag** | One name at the end of the list in the schema. The build makes the rest |
| **Something new that can change**, such as how far one sees | One name, its limit, and one `effects.times(...)` where that is worked out |
| **Something new that can be stopped** | One name, and one `effects.stops(...)` |
| **A new pool** | One name, and one line in `endure`. The compiler says if it is missing |
| **A new condition** | One field of `When` and its line in `when.rs` |
| **Something new to react to** | A deed, in `ontology/schema/deeds.ttl` |
| **A whole new piece** | One field that may be left out, and its lines in `effects.rs`. No other effect changes |

Fire gives its effect again in every tick in which it touches somebody. So an effect of fire that `AddsUp` needs a small `power`.

**Numbers never change.** Saves and messages know an effect by a number. The build gives a new one the next number, and keeps them in `ontology/effect-numbers.txt`.

## Where it lives

**One family is one file**, with the looks beside the effects:

```
ontology/
  data/effects/             fire, wounds, food              effects and how they look
  data/effects/limits       how far all of them together can change something
  schema/effects, when      what each piece is, and what one can ask for. shapes/ says what is allowed
crates/
  sim/src/effects.rs        begins, adds up, reacts, ends. Knows no world, so a test needs none
  sim/src/when.rs           whether a condition is true
  sim/src/systems/endure    puts on the dragon what effects.rs says
  sim/src/systems/react     looks at what happened in the tick, and gives what effects do then
  protocol/src/effects.rs   which, how strong, how long still
  client/src/badges.rs      which symbols are on the screen
```

Each dragon has one component, `Effects`, and each snapshot lists those of every dragon.

**Other plans only meet it at these places:**

| Plan | Gives | Asks |
|---|---|---|
| **Abilities** | An impact names an effect. What always works gives its effect in each tick | `is`, `isNot`, `stops` |
| **[Creatures](12-creatures.md)** | What you eat already, and what clings to you | How far you are noticed |
| **[Quests](https://github.com/DragonMMO/DragonMMO/pull/15)** | An effect can be a gift | `is` and `isNot` |

## What the build refuses

- a name, tag or field that isn't there, a number out of its range, and an effect without an end
- one that adds up without a most, or has a `whenFull` and never adds up
- one that is given by nothing, unless it says what it is for
- harm that goes on after somebody is beaten, or that takes more than 60 of 100 points alone
- effects that bring each other back without an end, also in a ring of several
- a tag that is asked for and that nothing makes, and two effects that each claim to be stronger
- something that can change or be stopped and that no system asks for, or that has no limit
- a reaction to what an effect can cause itself, to what nobody else does or suffers, or without a rest
- an effect that nobody can see or hear, and one that loses its number

It also looks for code that asks for an effect by its number, or that looks into the component.

## Why not a component, a script or a Rust file for each

**A component for each** is the usual way with entities, and burning was close to it. Then each effect is one more system, with its own state, its own place in a save and in the message, and its own idea of what adds up with what.

**A script or a file of code for each** can do anything. But then no program can say what thirty of them do together, and each can stop the game. With pieces, the build can check them, list them and limit them.

**The way out is always there:** what the pieces can't say becomes a new piece. If an effect needs an `if` that only it has, it is probably a feature of its own.

## What was tried

- **Burning does the same as before.** The recorder played 270 games with the old version and with this one, without the new effects and with the old claws. Every move, wound, flame and fire on the land is bit for bit the same. Only the sign that somebody burns differs, in 20 games: the flames of whoever gives up go out at once now. Before, one saw them for up to 4 s more, but they did no harm.
- **Fights last as long as before.** In 128 fights at each age, the middle one takes 21 s between hatchlings, 24 s between juveniles, 25 s between subadults and 29 s between adults. Without bleeding and with the old claws it is 21, 24, 26 and 30 s.
- **Two dragons with hot scales** fought for a minute. Of 11 bites, 4 set somebody on fire, and then it was over.
- **Everything at once:** for 1,000 seconds of game time, random effects of random strength come ten times a second. Nothing ever leaves its limits, and all of them end.
- **A game that was saved and loaded** goes on exactly the same with effects on a dragon.
- **Every check has an entry that breaks it,** and the build refuses each of them.
- **It costs little.** With 128 dragons, a tick takes 0.02 ms with 5 effects on each, and 0.15 ms with 20. There are 16.7 ms. In a message, each effect takes about 9 bytes.

**Not tried:** a network, and how any of it feels.

## To decide

| Question | Today |
|---|---|
| Which effects come next? | Open. [The plan for fights](9-combat.md#what-could-come-next) and the one for abilities have ideas |
| How far may all effects together go? | Half to double for harm, up to half more weight. To tune once there are several |
| Do animals have effects? | Not yet |
| Does an effect remember who gave it? | Only the fight does: whoever hurt somebody last has beaten it. Not the effect itself |
