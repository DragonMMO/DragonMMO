# Effects

*Proposed on 2 January 2027. Nothing on this page is built yet: burning works, but in a way of its own. The form of the data and the system were [tried in a throwaway copy of the game](#what-was-tried).*

**An effect is something that is on a dragon for a while, and what it does there.** Burning is the only one today. Others could be a wound that bleeds, a good meal, cold, fear, or the shells of barnacles.

**Each effect is an entry in a data file, put together from a few pieces.** Each piece is written once in Rust, and every effect can use it. No code knows an effect by name. So most new ones need no code, and one that needs a new piece leaves it there for all others.

This is about what changes for a dragon. How fire, smoke and dust are drawn is in [Rendering](3-rendering.md).

## Why not go on as now

Burning has two fields of its own in the state of a dragon, two numbers, a flag in the message, and lines in the code for fights, breath, fireballs, sounds and the picture. That is fine for one. Bleeding would need all of it again, and then a rule for what happens when somebody burns *and* bleeds. With thirty, nobody knows any more why a dragon is slow.

## What one looks like

**Burning, with today's numbers:**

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

Fire names it in its own numbers, as `"kindles": "dragon:Effect_Burning"`. The code for fire calls one line, `effects.give(rules.kindles, power)`, and knows nothing else about it.

**Cold that adds up, and then makes stiff.** Fire helps against it:

```json
{
  "@id": "dragon:Effect_Cold", "@type": "dragon:Effect",
  "summary": "Each breath of it makes you slower, and the last one stiff.",
  "lastsSeconds": 6.0, "again": "AddsUp", "atMost": 5.0,
  "makes": ["Cold"],
  "changes": [{"what": "StrengthReturns", "times": 0.85}],
  "endsWhen": [{"is": ["Burning"]}],
  "whenFull": ["dragon:Effect_Stiff"]
}
```

**Shells, for as long as something sits there:**

```json
{
  "@id": "dragon:Effect_Shells", "@type": "dragon:Effect",
  "summary": "As many as sit there. What sits there gives it again in each tick.",
  "lastsSeconds": 0.2, "again": "Renews",
  "changes": [{"what": "HarmTaken", "times": 0.94}, {"what": "Weight", "times": 1.04}]
}
```

## The pieces

An effect answers five questions. Only the first one always needs an answer:

| Question | Fields | Says |
|---|---|---|
| **How long, and what if it comes again?** | `lastsSeconds`, `again`, `atMost` | It `Renews`, `AddsUp` until there is most, or `KeepsStronger` |
| **What does it do?** | `overTime` | Gives or takes health, strength, food, water or fire all the time |
| | `changes` | Makes something more or less: harm, weight, hunger, how far animals notice you |
| | `stops` | What you can't do: fire, jaws, claws, dodge |
| **When?** | `onlyWhile` | It does something only then, such as at night. Its time goes on |
| | `endsWhen` | Any of these ends it, and keeps it from beginning |
| | `passesFaster` | Rest heals a wound sooner |
| **How does it get along with others?** | `makes` | What you are because of it, as a tag: Burning, Wet, Afraid |
| | `clears`, `keepsOff` | Which tags it takes away when it begins, and which can't come while it is there |
| **What comes after it?** | `whenFull`, `atEnd` | Other effects |

**Tags are what everybody else asks for.** A quest asks whether somebody is `Burning`, and never for an effect. Two kinds of fire can both make you that, and water helps against both.

**Conditions are the same list that [quests](https://github.com/DragonMMO/DragonMMO/pull/15) and abilities use,** in one place. Whoever is built first brings it.

## Few rules hold it together

- **Whoever gives an effect says only which one, and how strong.** That strength is one number, `power`. 1 is what the entry says. Twice the power is twice the harm, and a factor counts twice. It is also how much of a wound has added up, or how many shells sit there: whoever counts them gives the effect once, with that number.
- **One system does everything else.** `endure` begins effects, lets them go on and ends them. Nobody else does.
- **Nobody else asks for an effect.** Flight asks how many times as heavy the dragon is, with `effects.times(Changeable::Weight)`. Breath asks whether something stops it, with `effects.stops(Act::Fire)`. So thirty effects and none are the same line of code.
- **Every effect ends by itself.** What should stay is given again in each tick, and lasts 0.2 s. When the barnacle falls off or the cloud is gone, the effect ends, and nobody can forget to take it away.
- **Changes only multiply.** So their order never matters, and each says the same on its own as beside others.
- **All of them together have a limit,** one for each thing that can change. However many shells sit on you, you never take less than half the harm.
- **What follows an effect begins with the next tick.** So no chain of them can hold up the game.

## What the form can say

All of these were written down and used in the trial. They only test the form, and **none is decided**:

| Idea | How |
|---|---|
| A wound that bleeds, worse with each one, and less if you rest | `AddsUp`, `overTime`, and `passesFaster` on the ground without moving |
| Venom, where only the strongest counts | `KeepsStronger` |
| A feast, of which only the last one counts | Each meal makes the tag Feasting, and `clears` it |
| Salt water makes thirsty | `changes` Thirst |
| A smell that warns prey until you take a bath | `changes` Noticed, `endsWhen` in water |
| Wet skin doesn't burn | `clears` and `keepsOff` Burning |
| A torn wing until you are healed | `endsWhen` health is above 95% |
| A roar that makes afraid, and a friend who helps against it | `keepsOff` Afraid |
| Each bite in a row is stronger | `AddsUp` for 3 s, `changes` HarmDealt |
| Better hunting at night, or while you lie still | `onlyWhile` |
| Small fish that clean your wounds | `overTime`, given again as long as they are there |
| Smoke in which nobody breathes fire | `stops` Fire |
| New strength for a moment, and none after it | `atEnd` |

These need something new first. Each time it is one name or one field, and then it is there for all:

| Idea | Missing |
|---|---|
| Scales that burn whoever bites them | `answers`: an impact when something happens, with a rest. It needs the shared list of events. An answer never causes another answer |
| A shield that takes the next 20 points | A pool that harm empties first |
| A curse that jumps to whoever comes close | Giving an effect to others nearby, which abilities can do as soon as there is a reach for it |
| Looking like somebody else, or seeing less | Something the renderer knows, as one more look |

**Not everything that changes a dragon is an effect.** Hunger, growth, being held, and how full a fireball is keep their own state, because they have rules of their own. They can ask for the sums like everyone else.

## How one sees it

What an effect does is for the server, and how it looks and sounds is only for the client. So that is a second, small entry:

```json
{"@id": "dragon:EffectLook_Burning", "@type": "dragon:EffectLook", "looksOf": "dragon:Effect_Burning", "shownAs": "Flames"}
```

Flames bring what they have today, on the skin and as a sound. Each way to look is written once, and several effects can share it.

**Nothing new comes onto the screen for what you can see on the dragon.** For the others, such as a meal, the suggestion is a small symbol above the hotbar.

## Adding something

| You want | You touch |
|---|---|
| **A new effect** | Its entry, and the name in whatever gives it |
| **A new tag** | One name in the schema. The build makes the rest |
| **Something new that can change**, such as how far one sees | One name, its limit, and one `effects.times(...)` where that is worked out |
| **Something new that can be stopped** | One name, and one `effects.stops(...)` |
| **A new pool** | One name, and one line in `endure`. The compiler says if it is missing |
| **A new condition** | One field of `When` and its line of Rust, and quests and abilities have it too |
| **A whole new piece** | One field that may be left out, and its lines in `effects.rs`. No other effect changes |

## Where it lives

**One family is one file**, with the looks beside the effects:

```
ontology/
  data/effects/             fire, wounds, food, cold, ...   effects and how they look
  data/effects/limits       how far all of them together can change something
  schema/effects, shapes/effects                           what each piece is, and what is allowed
crates/
  sim/src/effects.rs        begins, adds up, ends. Knows no world, so a test needs none
  sim/src/systems/endure.rs the system: puts on the dragon what effects.rs says
  protocol/src/effects.rs   which, how strong, how long still
```

A dragon gets one new component, `Effects`, which replaces what burning has in `Fighter`. Each snapshot lists the effects of every dragon, so the flag for burning goes too.

**Other plans only meet it at these places:**

| Plan | Gives | Asks |
|---|---|---|
| **Abilities** | An impact `Give` names an effect. What always works gives its effect in each tick | `is`, `isNot`, `stops` |
| **[Creatures](https://github.com/DragonMMO/DragonMMO/pull/14)** | What clings to you, and what you eat | How far you are noticed |
| **[Quests](https://github.com/DragonMMO/DragonMMO/pull/15)** | An effect can be a gift | `is` and `isNot` |

The plans for creatures and abilities each have a small form of effects in them. This one would take their place.

## What the build refuses

- a name, tag or field that isn't there, a number out of its range, and an effect without an end
- one that adds up without a most, or has a `whenFull` and never adds up
- one that is given by nothing, unless it says what it is for
- harm that goes on after somebody is beaten, or that takes more than 60 of 100 points alone
- effects that bring each other back without an end, also in a ring of several
- a tag that is asked for and that nothing makes, and two effects that each claim to be stronger
- something that can change or be stopped and that no system asks for, or that has no limit
- an effect that nobody can see or hear, unless it says so

It doesn't have to look for names of effects in Rust. The build gives Rust only their numbers, so no code can ask for one.

## Why not a component, a script or a Rust file for each

**A component for each** is the usual way with entities, and burning is close to it today. Then each effect is one more system, with its own state, its own place in a save and in the message, and its own idea of what adds up with what.

**A script or a file of code for each** can do anything. But then no program can say what thirty of them do together, and each can stop the game. With pieces, the build can check them, list them and limit them.

**The way out is always there:** what the pieces can't say becomes a new piece. If an effect needs an `if` that only it has, it is probably a feature of its own.

## What was tried

In a copy of the real game that is thrown away:

- **Burning moved over completely:** state, fire, fireballs, message, the flames on the skin, soot and both sounds. In 270 recorded games with 1.18 million ticks, every move, wound, flame and fire on the land was bit for bit as before. Only the sign that somebody burns differs, in 1,399 ticks of 19 games. The flames of an opponent that gives up go out now. Today they burn on for up to 4 s and hurt nobody. And whoever is beaten by fire shows them for one tick longer.
- **The tests of the simulation, of the bodies that one sees and of the sound pass,** but for two that hold the number of the save version and have to be told the new one. In the ontology, four tests that count what there is have to be told too.
- **22 effects** went through the real build, everything in the first table of [what the form can say](#what-the-form-can-say) among them. What runs all of them is about 200 lines of Rust.
- **The systems of the game ask for the sums.** Smoke stops a real breath, salt water makes a dragon three times as thirsty, and venom takes as much as its entry says. A game that was saved and loaded goes on exactly the same with five effects on a dragon.
- **Everything at once:** for 1,000 seconds of game time, random effects of random strength came ten times a second. Up to 16 were there together, nothing ever left its limits, and all of them ended.
- **18 entries were broken on purpose, and all are refused now.** One got through at first, because the check took a test for a system. And one test found that fear and courage each kept the other one off, which the build refuses now too.
- **It costs little.** With 128 dragons, a tick took 0.03 ms with 5 effects on each, and 0.2 ms with 17, on one thread of a desktop PC that had other work too. There are 16.7 ms. In a message, each effect takes about 9 bytes.

**Not tried:** the game with a window, so nobody has seen or felt any of it. Claws, fireballs and trout don't ask for the sums in the trial yet, only bites, breath, flight, needs, sheep and deer do. `answers`, effects on animals, symbols on the screen, a network, the check for effects that nobody can see, and numbers that stay the same in old saves aren't written.

## How it gets built

Each row is a pull request of its own. **No piece comes before an effect that uses it**, so the first step is small.

| # | Step | Needs | Done when |
|---|---|---|---|
| 1 | **Burning moves over:** the component, `endure`, the message and the look, with only the pieces that burning uses | – | `dragon-ontology replay` shows the same fights as before, but for the flames of whoever gives up |
| 2 | **The first effect that one feels**, with `changes` and limits | A decision which one | People notice it without being told |
| 3 | **One that adds up**, such as bleeding, with the rest of the conditions | The shared list of conditions | Running away and resting is a choice |
| 4 | **Abilities give effects** instead of fire naming one | The system for abilities | Breath and fireballs have no line about burning |
| 5 | **Answers** to what happens | The shared list of events | Two dragons with hot scales don't go on forever |
| 6 | **A page of all effects** on the [site](site/index.html), and numbers for saves that never change, as [trees have](../ontology/tile-numbers.txt) | More than a handful of effects | One sees at a glance what gives each, and what helps against it |

Step 1 changes next to nothing that one can see. It is worth having alone, because every plan that waits for effects waits for that.

## To decide

None of these holds up step 1.

| Question | Suggestion |
|---|---|
| Which effect comes second? | Bleeding, because [the plan for fights](9-combat.md#what-could-come-next) has it next, or a good meal, because it is the easiest to feel |
| How far may all effects together go? | Half to double for harm, up to half more weight. To tune once there are several |
| Does the screen show them? | Only what you can't see on the dragon, as a small symbol above the hotbar |
| Do animals have effects? | Not at first. The form doesn't know whose they are, so a sheep could get them later |
| Does an effect remember who gave it? | Once something asks, such as a quest for beating somebody with fire |
