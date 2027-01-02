# Sound

The island has a natural soundscape with no music. Every effect and ambience recording came from OpenAI Sound. The edited recordings (`assets/sounds`) ship with the game. Playback needs no network connection, generation tool or account. New sounds come from Astra 6.3, and [Style](8-style.md#sounds) says what they should be like.

## Listen

| Key | What to listen for |
|---|---|
| R | Call. The jaw follows the call, and nearby birds go quiet for a few seconds. Allow 5.5 seconds between calls, which is `roarAgainSeconds` in [voice.jsonld](../ontology/data/dragon/voice.jsonld). You hear your own at once, and the simulation tells all others. It has no gameplay cost. |
| Hold E with a sheep | Listen for a crunch as the jaws close on each bite and a deep gulp as the meal slides down the throat. A hatchling needs more bites than an adult. |
| Hold E close to a dragon | Listen for the blow as claws take hold, and for each jerk of whoever wants to get free. All of that is borrowed from collisions and wingbeats, only deeper. Sounds of its own are still missing. |
| Right mouse button | Hold for fire. Listen for the first rush at the mouth and the crackling farther away after you let go. |
| 1 | Hold it to charge a fireball, and let go. Listen for the breath that the dragon draws, the crackle that gets higher and louder until a flare says that the ball is full, the rush as it leaves, and a deep burst that carries across the valley. Far away, you see it before you hear it. |
| [ and ] | Change the dragon's age. Compare the weight of its steps and the pitch of its breathing. The youngest dragons have their own calls. |
| T and G | Change the hour, and compare the beach, the lake and the meadow. Listen for the night chorus beside fresh water. |
| P | Leave the dragon with the free camera. Turn to place it in one ear, put a ridge between you and it, or take the camera underwater. |
| M | Mute or restore the sound. |
| - and = | Lower or raise the volume by five percentage points. The number pad works too. Changing volume also lifts the mute. |
| F3 | Show volume, mute and device status. |
| F5 | Reload [the mix](../ontology/data/client/sound.jsonld) while playing, after a build of the ontology. F8 changes it at once. |

The game remembers volume and mute in `DragonMMO/volume.txt` beside the world save. Losing focus fades the sound out unless `muteUnfocused` is false. A missing output device leaves the game playable. The client tries to reconnect every five seconds.

## What makes the sound change

- **Flight.** The shoulder angles drive downstrokes and recovery strokes. Opening and folding the wings, pulling out of a dive and sweeping close to rock or trees have separate sounds. The rush over the wings changes with speed, bank and load.
- **Contact.** Each paw samples the material under it. The eight sounds are turf, leaf litter, mud, gravel, sand, stone, bare earth and shallow water. Each has five variations. A landing combines one impact with the surface. A collision layers a strike or branches, the weight of the body, the surface and a grunt, all by how hard it is, and what slides over the land can be heard all along. Swimming follows the paddle stroke, with a wake that grows with speed.
- **Voice.** Breathing follows the same phase that moves the chest. Exertion and the remaining burst reserve change the breathing. A call leaves a pause before the next breath.
- **Fire.** Ignition follows the first burning drops. A tap too short to light stays silent. The jet follows the mouth and changes with pressure and body size. As the last drops burn away, the crackle travels with them. A dragon that catches fire does so with a deep blow and a cry of pain, and crackles until it is out. A fireball begins with a sharp breath in. While it grows, its crackle gets louder and higher, and a small flare says when it is full. It roars on its way, higher while it comes and lower as it flies away. Sound goes 343 m in a second, so a burst is heard as much later as it is far away. It layers a deep ignition with the weight of a landing and with what it hit: earth, branches or water. These are the recordings of other things, played lower, until it has its own.
- **Sheep.** The client listens to nearby sheep in the snapshot. Rams call lower than ewes, and lambs have their own calls. Fleeing brings louder, more frequent calls. Up close you hear bites of grass and the hooves of up to three moving sheep.
- **Other animals.** All with hooves graze and run with the same sounds, and `stepPitch` makes them deeper or higher. What one calls with is `call` in [its file](../ontology/data/creatures), and the recordings are in its folder in `assets/creatures`. Deer have none yet.
- **Trout.** Within four metres underwater you hear the flick of a swimming trout's tail. A shoal shares a short pause between strokes. At the surface a feeding trout makes a small plip. A jump starts with a sharp spray and ends with a deeper splash. Smaller fish sound lighter and higher.
- **Place.** The camera hears direction and distance. In chase view, the ground and water sounds stay near the body. Wind exposure, tree cover, sunlight and nearby shorelines shape the ambience. The nest and steep walls reflect sound. The underwater mix muffles the world while leaving interface cues clear.

## Adjust the mix

The six gains in `sound.jsonld` are linear, from 0 to 2. A value of 1 keeps the authored level. `master` applies to everything. `island` controls weather, wildlife and water, `flight` the air rushing past, `movement` wings, feet, impacts and swimming, `voice` breaths and calls, and `interface` key and save feedback. The build of the ontology refuses a gain outside of this range. Restart to hear changes to the FLAC files themselves.

The `island` gain includes all animals and fish. The `voice` gain includes eating and the whole fire breath, from ignition to the last crackle.

[The sound bank](../crates/client/src/sound/bank.rs) lists 18 looping layers and 141 individual effects. The 16-bit, 32 kHz mono and stereo FLAC files occupy about 27 MiB. Loops have their crossfades baked in. For a new or replaced sound, keep the sample format, trim the onset and taper the edges of individual sounds. Number variations from 1.

[The client](../crates/client/src/sound) decodes the files once at startup. It reads contacts and wing motion on each received simulation tick, including ticks between pictures. Snapshots carry the impact speed and paddle phase. The simulation and save file contain no audio state. A bounded queue feeds the stereo mixer, which plays up to 32 individual sounds over the loops. The device callback needs no file access, lock or allocation.

## Check a change

Run `cargo test --release --locked -p client sound::` to check the sound bank, loop seams, events, spatial mix, volume and peak limits. The tests work without a sound card or window.

For a listening pass, give each desired recording a fresh output path. These PowerShell commands write stereo 48 kHz WAV files into the system temporary directory. They leave personal volume settings alone.

```powershell
$env:DRAGON_SOUND_CAPTURE = Join-Path $env:TEMP "Dragon-flight.wav"
$env:DRAGON_AMBIENCE_CAPTURE = Join-Path $env:TEMP "Dragon-island.wav"
$env:DRAGON_FIRE_CAPTURE = Join-Path $env:TEMP "Dragon-fire.wav"
$env:DRAGON_PASTURE_CAPTURE = Join-Path $env:TEMP "Dragon-pasture.wav"
$env:DRAGON_FISH_CAPTURE = Join-Path $env:TEMP "Dragon-trout.wav"
$env:DRAGON_MEAL_CAPTURE = Join-Path $env:TEMP "Dragon-meal.wav"
cargo test --release --locked -p client sound::tests:: -- --nocapture
Remove-Item Env:DRAGON_SOUND_CAPTURE, Env:DRAGON_AMBIENCE_CAPTURE, Env:DRAGON_FIRE_CAPTURE, Env:DRAGON_PASTURE_CAPTURE, Env:DRAGON_FISH_CAPTURE, Env:DRAGON_MEAL_CAPTURE
```

The flight includes a call, run, launch, climb, dive, landing, swim and a visit to the nest. The island recording spends eight seconds each at the beach, in trees, by a river, at the lake, in the meadow, underwater, in the cave and on the summit. The tests refuse to overwrite an existing recording.

The fire recording includes a short tap and a sustained jet until the fuel runs out. The pasture recording starts beside a lamb. The dragon arrives five seconds in and breathes fire for three seconds. The trout recording plays ten strokes, rises, launches and plunges in turn through the game mixer. The meal recording alternates a hatchling and an adult five times, then ends with five seconds of silence for a dropped meal. [Prompts and edits](../art/sounds/README.md) describe how the recordings were made.

Run `cargo test --release --locked -p client output_device_consumes_silent_frames -- --ignored` to check that the default device consumes buffers without playing sound.
