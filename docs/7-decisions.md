# Decisions

Most of the design is still open. This page says how firm each thing is, so that nobody builds on sand or argues about something that was settled long ago.

- **Settled**: the project is built on it. Changing it needs a very good reason.
- **Assumed**: a first idea that is written down or built, so that work can go on. Better ideas are welcome.
- **Open**: nobody has decided. Don't build something large on a guess.

To move something, open an issue or change this page in a pull request, and say what it would touch.

## Settled

| Topic | Decision |
|---|---|
| Who you play | A dragon. No humans and no riders |
| First goal | A singleplayer demo with one island and one species |
| World | [Several islands](1-architecture.md#world-data) with open sea between them, on 16 km at first. The first island stays as it is |
| Science | Plausible biology and real physics. Every exception is in the [list of cheats](2-flight-and-biology.md#the-cheats) |
| Flight | Easy before exact. A dragon goes where the player looks, glides without a key, and hovers once it has braked. It sinks slowly in both. [Its rules](2-flight-and-biology.md#flight-on-key-poses) know no lift or drag |
| Air | It stands still for dragons. No wind, gusts or thermals push the player around |
| Structure | A simulation without a window, and a client. They only talk through commands and snapshots |
| Species | The one we have is the drake, with four legs and two wings. Others, such as wyverns and water dragons, come later and get bodies of their own |
| Technology | Rust, wgpu on Vulkan, our own engine. Libraries for windowing, entities and audio devices |
| Platforms | Windows and Linux |
| Look | [Realistic](8-style.md), like a wildlife film with dragons in it |
| UI | [Clean and out of the way](8-style.md#ui). What the world can tell, the screen leaves out, so no compass, speed or height |
| Ability slots | Eight, each with a key that never changes: both mouse buttons, Q, R and 1 to 4, as most online games have it. Moves will be able to change places. E is for what is in the world, so no slot has it |
| Making assets | New models come from Opus 5.6 with Python scripts for Blender, new sounds from Astra 6.3. Whoever has no access [asks on Discord](https://discord.gg/9RkuZuSSH) |
| Assets | [No third-party assets](../CREDITS.md#the-rule), whatever their licence. Everything is made for this project. Fonts with an open licence and code libraries are allowed |
| Large assets | Not in Git. They are [packs in a release](../CONTRIBUTING.md#large-assets), and `assets/packs.ron` says which ones fit the code |
| Licence | [MIT](../LICENSE) for code, art and sound. Origins are in [Credits](../CREDITS.md) |

## Assumed

| Topic | For now | Where |
|---|---|---|
| One source for the design | An ontology describes definitions, state, systems and rules, and a build checks it and generates code from it | [Architecture](1-architecture.md#the-ontology) |
| Two ways to move | Key poses are the default, trained reflexes are one key away. One of them should go in the end | [Flight](2-flight-and-biology.md#how-a-dragon-moves) |
| Size | 625 kg and 10 m at hatching, 4.9 t and 20 m as an adult | [Flight](2-flight-and-biology.md#the-cheats) |
| Growth | Mass is the only growth value, and everything else follows from it | [Biology](2-flight-and-biology.md#body) |
| Looks | Every dragon [looks different](11-looks.md), by chance until there are genes. No fins, because a species that swims may have them, and no antlers. A look never changes how a dragon flies or fights | [Looks](11-looks.md) |
| Needs | Burst, hunger, water and health exist. Growth is open | [Biology](2-flight-and-biology.md#body) |
| Eating | Raw or toasted, in flight or on foot. Toasted fills more. Deer are good for strength and sheep for fire, and only the last meal counts. Nobody starves, but the hungry tire. Eaten sheep and deer come back while no dragon is near | [Hunger](2-flight-and-biology.md#hunger) |
| Drinking | On purpose, with the key for hunting. Swimming alone fills nobody. An empty dial has no effect yet | [Water](2-flight-and-biology.md#water) |
| Abilities | Bite, claws, tail and breath | [Demo](4-demo.md#in-the-demo) |
| Grabbing another dragon | With E, like a sheep, in the air and on the ground. From behind it costs strength, less for a bigger dragon, and bites cost nothing. Face to face both hold on for a few seconds | [Combat](9-combat.md#grabbing-another-dragon) |
| Effects | Whatever is on a dragon for a while is data, and one system runs all of it. The screen only shows those that one can't see on the dragon | [Effects](15-effects.md) |
| Burning | Fire blackens grass and takes the leaves off trees, and creeps on only a little. Burnt land stays burnt, also in saves | [Rendering](3-rendering.md#burning-land) |
| Other life | Flocks of sheep and smaller herds of deer as food for dragons, and trout, which all exist. A region only says how dense their herds are, from 0 to 100%. How many there are and where they live is luck, in every world. Then fish as food, and one rival dragon | [Demo](4-demo.md#in-the-demo) |
| Biomes | Each is an island of its own. The desert comes first, and volcanoes later. They grow beside the demo and don't hold it up | [Architecture](1-architecture.md#world-data) |
| The arc | From the nest to ruling the summit, in one or two sittings | [Demo](4-demo.md#the-experience) |
| Getting the game | A small zip for Windows. The game gets its large assets by itself, so there is no installer and no launcher. New versions are downloaded by hand | [Contributing](../CONTRIBUTING.md#the-download-for-players) |
| Quality target | 60 fps at 1080p High on an RTX 4060 class card. Not measured on one yet | [Rendering](3-rendering.md#hardware-targets) |
| Music | None, only a natural soundscape | [Sound](5-sound.md) |
| Online shape | 64-128 players on a server, one server process for each world | [Demo](4-demo.md#build-order) |

## Open

**The game**

| Question | Holds up |
|---|---|
| Should thirst have a penalty, and how long does growing up take? | Needs and growth |
| Which attacks does a dragon have, and what does losing a fight cost? There is a [first try](9-combat.md) | Abilities, rival |
| Which [effects](15-effects.md) come after burning, bleeding, venison and mutton? | Combat, food, creatures |
| What does dying cost, and where do you come back? | Nest, saves |
| Does burnt land grow back, and how fast? | Needs, sheep |
| What is there to do for an adult that rules the summit? | The arc |
| Does it matter whether a dragon is male or female? So far it is one trait of its look | Growth, later genetics |
| Which genes are there, and how do the young inherit them? | Genetics |
| Must a species be data instead of code? | [Split 6](6-modules.md#where-we-still-collide) |
| Beyond fire charge, stamina, food and water, which needs should the HUD show? | HUD |

**Name**

| Question | Holds up |
|---|---|
| What is the real name? | Anything public |

**Technology**

| Question | Holds up |
|---|---|
| Who has a midrange PC for measuring? | Milestones 2 and 3 |
| Do bodies have to collide with each other? Dragons only push each other apart softly now, or slide along each other in a hold, without a physics library | Combat, herd |
| Which network library? QUIC through `quinn` is the first candidate | Online play |
| Should players be able to add their own content? | Data formats |

**The community**

Pull requests can come at any time now, so these are urgent.

| Question | Why it matters |
|---|---|
| Who looks after which module, and who merges? | Reviews |
| How do we settle a disagreement about design? | Everything above |
