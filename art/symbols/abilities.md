# Ember & Sky ability paintings

[The sheet](../../assets/ui/abilities.png) contains the three active paintings in hotbar order. The client draws labels, frames and meters separately. Empty slots have no artwork.

![Fire breath, fireball and grab](../../assets/ui/abilities.png)

The game uses a 576 × 192 RGBA PNG. The first and second tiles of the original six-tile sheet supply fire breath and grab. The fireball was made separately with the built-in OpenAI image generation tool, using that sheet as a style reference. Pack the 576 × 384 source sheet and the new painting from the repository root with this command.

```
ffmpeg -i sheet.png -i fireball.png -filter_complex "[0:v]crop=192:192:0:0[breath];[0:v]crop=192:192:192:0[grab];[1:v]scale=192:192:flags=lanczos,format=rgba[ball];[breath][ball][grab]hstack=inputs=3,format=rgba" -frames:v 1 -compression_level 9 assets/ui/abilities.png
```

The small meter symbols come from [make.py](make.py). Run `python art/symbols/make.py` from the root after changing the outlines.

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
