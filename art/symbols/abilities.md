# Ember & Sky ability paintings

[The sheet](../../assets/ui/abilities.png) holds six 192 × 192 paintings in one row. The game uses all of them. The third one was made for grabbing, and shows a paw with claws, so it stands for the swipe now. The client draws the frames, meters and key labels separately, including labels for empty slots.

![Fire breath, fireball, grab, bite, dodge and roar](../../assets/ui/abilities.png)

The original six-tile sheet supplied fire breath and grab. The built-in OpenAI image generation tool made fireball separately, then bite and dodge together using the three-tile sheet as a style reference. Roar used the five-tile sheet as its reference. To build the 1152 × 192 RGBA sheet from the original 576 × 384 sheet and the three additions, run the following command from the repository root.

```
ffmpeg -i sheet.png -i fireball.png -i bite-dodge.png -i roar.png -filter_complex "[0:v]crop=192:192:0:0[breath];[0:v]crop=192:192:192:0[grab];[1:v]scale=192:192:flags=lanczos,format=rgba[ball];[2:v]scale=384:192:flags=lanczos,format=rgba[pair];[3:v]scale=192:192:flags=lanczos,format=rgba[roar];[breath][ball][grab][pair][roar]hstack=inputs=5,format=rgba" -frames:v 1 -compression_level 9 assets/ui/abilities.png
```

The small meter symbols come from [make.py](make.py). Run `python art/symbols/make.py` from the root after changing the outlines.

## Roar prompt

```text
Paint ONE square full-bleed game ability icon for ROAR. The attached horizontal DragonMMO ability sheet is a style and dragon reference only. Output just one painting. Match the rich painterly fantasy rendering, bold natural anatomy, dramatic dark outlines and brilliant highlights of those game icons. A regal mature forest-green dragon with swept ivory horns, golden eye and gold plated throat throws its head back and roars powerfully toward the UPPER LEFT. Show a large clear side profile, jaws thrown wide, silhouette of the arched neck sweeping from the LOWER RIGHT, crest flowing off the right edge. TWO boldly readable concentric crescents of luminous white-lilac sound energy radiate outward from the open mouth into the open space on the left, like ripples in the air. The arcs are separated, tapering and curved, with a violet glow. Deep royal purple and violet stormy backdrop, lavender rim light on the green scales. Read instantly at 48 pixels, strong graphic composition and large shapes. Keep lower left corner quiet for the game's key overlay. No fire or breath beam, no extra dragons, no lettering, no UI, no frame, no divider, no grid, no text.
```

## Bite and dodge prompt

```text
Paint a new two-tile ability sheet for DragonMMO. The attached three-tile sheet is the style and dragon design reference only. Output a 2:1 wide image of precisely TWO equal SQUARE paintings touching at the exact center, full bleed, no divider, gutters, frames, logos, text, symbols or UI. Match the bold naturalistic painted fantasy game art, deep shadows, bright rim light and dark forest-green dragon with ivory horns and a fierce golden eye. Each action must read instantly at 48 pixels. Keep the main action clear of the lower left corner of each square.
LEFT square BITE: extreme closeup of snapping dragon jaws. The green dragon lunges from the left in three-quarter view toward the right and slightly toward viewer, huge curved ivory fangs on the upper and lower jaws closing around a dark burgundy gap. Strong contrasting crescent rows of bright triangular teeth dominate the center of the icon, visible eye at upper left. Crimson and dark wine red background, a few sharp slashes of red light. No fire, no victim, no blood.
RIGHT square DODGE: dynamic diagonal evasive swerve. A sleek green dragon's head in profile with mouth tightly closed and swept-back horns, golden eye, neck sharply banking up to the RIGHT out of the way, filling the square. Sweeping luminous icy white and turquoise curved wind trails arc up from the left behind and around the head, a faint ghosted blue afterimage behind it indicating rapid sideways displacement. Electric cyan against midnight cobalt blue. Strong clean silhouette, no fire, no open mouth.
```

## Fireball prompt

```text
Make one square, full-bleed game ability painting of a FIREBALL. The attached DragonMMO sheet is a style reference only. Paint a single tile, no grid. A large round incandescent ball of fire flying from the upper left toward the lower right, its center slightly right of center. Clearly readable circular silhouette with a white-gold molten core and vivid curling orange and crimson flames trailing off the top left. Against a dark midnight blue smoky background with a few flying sparks. Painterly high-contrast fantasy action art with crisp, bold shapes like the reference, readable at 48 pixels. No dragon, no lettering, no border, no symbols, no UI, no frame.
```

## Original image prompt

```text
Create ONE seamless, professional illustrated GAME ABILITY ICON ATLAS for an original realistic dragon survival game. A 3:2 landscape image, precisely 3 equal columns x 2 equal rows of six SQUARE illustrations touching edge to edge. Each square is a fully independent full-bleed mini painting with its own background. Absolutely zero gutters, zero margins, NO strokes or frames around the squares. No lettering or text, UI, runes, symbols, keycaps, logos, or numbers. All six equally sized cells must be filled.
Style: beautifully drawn hand-painted natural history meets highly legible action game art. Bold simplified form, strong silhouette, intense directional rim light, painterly dark outlines, realistic animal anatomy, a few crisp scales and muscles. A single huge close-up subject filling each square with contrasting colors and backgrounds. Readable tiny at 48px. A consistent mature forest-green European dragon with ridged swept-back ivory horns, golden eyes, leathery golden-amber wing membranes, powerful crocodilian scalation. Distinct complementary palettes across tiles. No busy scenery.
Top left square FIRE BREATH: Green horned dragon's side profile on the left looking right, sharp gaping jaws blasting a huge brilliant streaming yellow-orange jet of flame toward the lower right, filling half the tile against deep burnt red.
Top middle square GRASP: Extreme close-up of a single dark jade scaly reptilian forefoot reaching down from top right, three big clearly separated, curved pale hooked talons aggressively curling toward bottom left. Bright mint green and deep teal motion behind. No face.
Top right square CALL: dramatic closeup of the dragon's gold-green throat sweeping up from the lower RIGHT and roaring with open mouth facing diagonally UP LEFT, crest against violet dusk, three curved pale lilac sound waves sweeping out from mouth. No fire.
Bottom left square ASCEND: iconic single huge upward extended bat-like dragon WING in profile pointing UP, with elegant dark green jointed bones and warmly lit translucent orange-yellow membranes, bright blue sky with a couple of bright clouds beneath. No head, no whole creature.
Bottom middle square DESCEND: full dark green dragon diving straight down headfirst toward bottom center, both wings swept back HIGH on either side, V silhouette on pale icy blue with white vertical speed lines.
Bottom right square SPRINT: dynamic green dragon's lean aerodynamic head seen in profile zooming to the RIGHT, mouth closed, horns swept back, yellow eye glaring, white horizontal speed trails behind its head against a golden olive sunlit background. No wings, no fire.
Give each illustration one clear readable action. The six illustrations should all feel like a cohesive creature ability set. Strict 3 by 2 grid, fill all the canvas.
```
