# Sheep, fire breath, trout and dragon meals

These are the prompts used with OpenAI Sound. The game ships the edited FLAC files in the sounds pack. It needs only those files.

To repeat the edits with the original 48 kHz WAVs, run `python art/sounds/edit.py <source-folder> <output-folder>` with FFmpeg on the path. The output folder should be empty. Compare the result with `assets/sounds` before replacing files. A new recording will need its own cut times.

The four adult bleats also supply the lower ram calls. Two lamb calls, five hoof sounds and two bites come from separate recordings. The two ignitions use the starts of `ignite` and `flame`. The sustained jet crossfades two speeds of the steady portion of `flame`. The crackle loops independently so it can outlast the jet.

### meal.wav (10 s)

Run `python art/sounds/meal.py <source-folder> <output-folder>` with both `meal.wav` and `gulp.wav` in the source folder. The first recording yielded three distinct bites. Each combines the jaw impact with a slower, filtered crunch from another bite. The second recording supplied two swallows. Each ends with a little breath from the first recording.

> Close dry mono wildlife foley library for a naturalistic dragon game. A very large reptile eating meat, powerful and satisfying. Six isolated one-shot sounds separated by clean silence. Detailed, tangible and weighty. No human sounds, growls, roars, ambience, reverb, voices or music.

> 0–5.6 s — Four separate meaty chomps at 0.25, 1.6, 3.0 and 4.4 seconds. Each a single forceful bite into a roast joint, crisp quick cartilage crackle with a solid low jaw clop underneath and a short juicy fibrous crunch, dying immediately to silence. Subtly different bites by the same animal. No slurping or chewing in between.

> 5.6–10 s — Two isolated deep satisfying swallows at 5.95 and 8.05 seconds. A large mouthful slides down a very big animal's muscular throat with a soft fleshy catch, a rich resonant descending gulp and a short soft nasal puff of air. Silence after each. Natural and close, no exaggerated burping or vocalizing.

### gulp.wav (5 s)

> Two separate, very clear gulping sound effects, a close dry mono foley recording of a large animal swallowing a single big mouthful of food each time. At 0.3 seconds a distinct moist fleshy glunk, a deep hollow rounded double gulp sliding down the throat, falling in pitch, then silence. At 2.7 seconds a second similar low thick gulp. Tangible, soft and satisfying. Only the physical sound of swallowing, no breathing, no growl, no voiced sounds, no burp. No music, ambience, splashes, reverb or other sounds.

### sheep.wav (9 s)

> Isolated natural sheep bleats for a game sound library, close dry mono field recording of one adult ewe. Four separate calls, each starting after quiet at 0.3, 2.5, 4.7 and 6.9 seconds. Gentle short questioning nasal baa, longer warm wavering baa, short low gruff bleat, then an urgent loud alarm bleat. Distinct silences between calls. Real animal, no other animals, no people, no wind, no ambience, music or reverb.

### lamb.wav (7 s)

> Close dry mono sound effects recording of a single young lamb giving three separate small high thin plaintive wavering sheep bleats, at 0.3, 2.6 and 4.8 seconds, the last call more urgent. Clear silence between each call. Real farm animal, no people, no other sounds or ambience, no reverb or music.

### flame.wav (11 s)

> Close dry mono game sound effect of a powerful continuous jet of real fire pouring out of a huge dragon's mouth. At 0.2 s a quick guttural breath and punchy hot WHUFF of ignition, immediately into a broad deep rolling, turbulent roaring column of flame with a violent rushing air texture and fluttering edges. Steady full pressure from 1 through 9 seconds, consistent level and pitch suitable for seamless looping. At 9 seconds fuel cuts off suddenly leaving a soft sputtering crackling flame tail dying into silence. Only fire, no creature vocal, no mechanical tones, no explosion, no music or reverb.

### ignite.wav (7 s)

> Three separate short blasts of dragon fire, realistic close dry mono game sound effects. Each is a rapid throaty airy puff igniting into a heavy bassy whoosh of flame, then burning away quickly in a flutter of hot embers. At 0.2, 2.5 and 4.8 seconds with clean silence between. Organic turbulent fire and breath only, no animal calls, no metal, no explosions, no music, no reverb.

### hooves.wav (7 s)

> Clean dry mono close foley of real sheep hooves on grassy earth. Eight individually spaced hoof steps one by one at a slow walk. Each is a small distinct cloven hoof thock, short soft earthy thump and a crisp little scuff of grass. Light agile animal. Silence between hits. No voices, bleating, birds, music, background ambience or reverb.

### graze.wav (6 s)

> Close dry mono isolated field recording of a sheep quietly grazing. Three separate little bites of grass, at 0.3, 2.2 and 4.2 seconds. Each bite is a small crisp rip of grass blades followed by a soft brief leafy chewing crunch, then silence. No bleating, no wind, no other animal sounds, music or reverb.

### embers.wav (14 s)

> Close dry mono game ambience of flames burning vigorously on the ground, small irregular snaps and crackles over a constant sizzling, fluttering rush of flame. Natural open fire, no wind, music, voices, reverb, or other sounds. Consistent intensity from start through end, suitable for seamless looping, no intro or fade.

### trout.wav (17 s)

Run `python art/sounds/trout.py trout.wav <output-folder>` with NumPy, SciPy and SoundFile installed. The script cuts the Sound recording into three tail strokes, two feeding rises, three launches and three plunges. It blends a short filtered section of the game's `water/wake.flac` into each tail stroke. The client chooses a variation, then adjusts pitch and gain for the size of the fish.

> Professional dry wildlife game sound effects library, eight separate isolated freshwater trout foley sounds with clear silence between events. Very close detailed natural water textures, small fish scale. No music, voices, birds, wind, flowing water, reverberation or background ambience. First two are soft underwater tail swishes, next two are tiny sucking plips at the surface, then two fast splatters as a fish leaps out, finally two heavier splashes as it lands.

> 0–4 s — Close underwater hydrophone. Three separate soft low swishing water pulses at 0.25, 1.5 and 2.8 seconds as a 15 inch fish flicks its tail passing by the microphone. Gentle muffled fluid turbulence, little bubbly ticks. Silence between.

> 4–7.3 s — Above water. Two isolated delicate trout feeding rises at 4.2 and 5.8 seconds. Tiny rounded sucking plip, a little gulp of water and a few drops. Silence between.

> 7.3–11.5 s — Two quick independent splashes at 7.5 and 9.6 seconds. The trout bursts out of still water, a sharp flick of the tail and a short bright spray of fine droplets falling, silence between.

> 11.5–17 s — Two isolated fuller water impacts at 11.7 and 14.3 seconds. Fish reentry. Compact hollow kerplunk, slap of tail on water, little cascade and droplets pattering on the surface dying away each time.
