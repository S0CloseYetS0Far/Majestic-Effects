# Changelog

## 1.27.0 — 2026-12-26

**Faster in Standard mode**, with the same looks: the 64 plug-ins together take a quarter less time
than in 1.26. Time added to a 1080p video frame, old and new:

| Effect at its defaults | 1.26 | 1.27 |
|---|---|---|
| M_Dissolve (at 40 %) | 2.3 s | 0.7 s |
| M_Blur | 2.3 s | 1.1 s |
| M_Glint | 3.1 s | 1.5 s |
| M_NeonEdges | 2.1 s | 1.1 s |
| M_DropShadow | 1.4 s | 0.7 s |
| M_PrismLens | 2.7 s | 1.7 s |
| M_ChromaSplit | 2.5 s | 1.6 s |
| M_BokehLights | 1.3 s | 0.8 s |
| M_Scramble | 1.4 s | 0.9 s |
| M_Caustics | 1.5 s | 1.0 s |
| M_CloudsFX | 1.7 s | 1.3 s |
| M_LightRays | 2.9 s | 2.3 s |

* M_ChromaSplit had become slower in 1.26 through its new *Reflect* edges. It is now faster than
  before that too.
* Wide blurs with repeated edges are worked out at half size in Standard mode. Over 426 looks on
  test footage the picture stayed within one step of 255 of 1.26, except for a single pixel in one
  M_Textures pattern.
* Fast mode renders at the same speed as before; M_Glint is a little faster.

## 1.26.0 — 2026-12-26

All 78 effects were tried on real footage with cuts, which showed what test pictures didn't.

**Scene cuts.** Effects that read other frames used to mix the two shots at a cut. Now they
notice it:

* M_FlowMotionBlur no longer smears the next shot in, and M_FlowRetime shows the nearer frame
  whole instead of a morph.
* M_Deflicker, M_CleanPlate, M_TrackedWhip and M_EditTools' frame repair stay inside the shot.
* Two very similar views of the same place can still pass for one shot.

**Fixed in Fast mode:** full-size footage got a thin white line round the frame in M_NeonEdges and
darker borders in M_BloomGlow. Both now look the same as in Standard mode, and are faster.

**M_TimeTools** *Time Average* came out 10 % too bright at its default 10 frames (and at any other
even number). It keeps the brightness of the footage again.

**Better starting values** (only when you add the effect; saved projects keep theirs):

* M_Defocus: Threshold 90 and Highlight Boost 0. Bright pictures no longer blow out.
* M_Glint: Threshold 70.
* M_SpeedBlur and M_ChromaSplit: Edges on *Reflect*, so footage keeps clean borders. For logos and
  other small layers choose *Transparent*.

**Projects saved with 1.20 or older:** 594 looks were opened again in this version. Besides the
effects named under 1.22 and 1.23, these also take new starting values and can look different:
M_Kaleido (Spin), M_NoiseReveal (Stretch), M_TileScatter, M_Caustics, M_LensWarp, M_TrackedWhip and
M_EditTools *Motion Detect*.

**Faster** in Fast mode: effects that read other frames now work on one while EffectCraft makes the
next. Time added to a 1080p video frame, old and new; most of what is left is EffectCraft making
those frames:

| Effect at its defaults | 1.25 | 1.26 |
|---|---|---|
| M_CleanPlate | 560 ms | 440 ms |
| M_Feedback | 300 ms | 250 ms |
| M_TimeTools | 265 ms | 235 ms |
| M_Deflicker | 260 ms | 225 ms |
| M_FlowMotionBlur | 220 ms | 200 ms |

## 1.25.0 — 2026-12-26

**Previews look like the final picture.** At Half or Quarter resolution some effects looked clearly
different from the finished frame. A new check compares both for every control, and these were
put right (at full size nothing changes):

* M_LightDissolve *Zap* and *Edge Rays*, and M_LightRays from edges, were up to twice as bright.
* M_VideoDamage's JPEG blocks and M_TimeTools' *Pixel Mosh* blocks were twice as large.
* M_EdgeStyle's edges were twice as strong, and M_Grunge's emboss too.
* M_Mosaic's thinnest joints were too wide with small tiles, and M_Dissolve *Pixelate* started
  with blocks that were too large.

**Nothing cut off on small layers (Fast mode).** A logo, an image or a small solid now gets room
around it for what an effect draws past its edge. M_DropShadow showed nothing at all on such a
layer. The others were cut off at its edge: M_GlowFX, M_Glint, M_LightRays, M_Blur, M_Defocus,
M_MatteOps and M_Shake. M_BloomGlow, M_NeonEdges and M_SpeedBlur already had this; M_SpeedBlur
now has it for zooms, spins and colours apart too. Full-size
footage gets none, so it renders as fast as before. Plug-ins can't ask for this room: in Standard
mode an adjustment layer is still the way.

**Fixed in Fast mode:**

* M_BloomGlow's reflected edges did nothing.
* M_SpeedBlur with *Edges* on Tile or Reflect and a very long zoom or spin gave up at 1080p and
  left the picture unblurred. On 4K frames such blurs took gigabytes of memory; now they need
  at most about 1.6 GB.
* M_Feedback could draw wrong pixels on pictures one pixel wide or high.

All 78 effects were tested once more with random and extreme settings, for the first time on
full-HD frames too: about 190,000 renders without a crash or a broken pixel.

**Faster** in Fast mode at 1080p, old and new:

| Setting | 1.24 | 1.25 |
|---|---|---|
| M_FlowMotionBlur at its defaults | 117 ms | 81 ms |
| M_GlitchJitter at its defaults | 64 ms | 51 ms |
| M_MotionTransition *Floating Strips* with wide strips | 107 ms | 68 ms |
| M_SpeedBlur's zoom and spin blur alone | 38 ms | 31 ms |

New for developers: the helper's `--audit` lists controls that change nothing and previews that
look unlike the full picture.

## 1.24.0 — 2026-12-26

**Closer to the effects they stand in for.** About 155 new controls in 45 effects (the guide lists
them under each effect as *Added in 1.24*). Among them: Floating Strips in M_MotionTransition,
Grain Remove in M_Sharpen, flares on tracked spots in M_CameraFlare, floating lights and up to 16
chromatic steps in M_PrismLens, near and far glow, cat's-eye and lens noise in M_DepthFX, boiling
M_CloudsFX, film pulldown in M_FilmDamage, a fish-eye screen in M_VideoDamage, skin shine and
shadows in M_Looks, a motion-vector view in M_FlowRetime, and Vertical Edges of their own in
M_SpeedBlur, M_NoiseWarp, M_LensWarp and M_Shake.

**Faster.** In Fast mode at 1080p, old and new:

| Setting | 1.23 | 1.24 |
|---|---|---|
| M_DepthFX at its defaults | 72 ms | 36 ms |
| M_DepthFX *Depth Defocus* | 74 ms | 40 ms |
| M_Feedback at its defaults | 51 ms | 22 ms |
| M_CleanPlate at its defaults | 50 ms | 31 ms |
| M_EdgeBlur at its defaults | 43 ms | 18 ms |
| M_Shake at its defaults | 10 ms | 6 ms |
| M_NoiseWarp *Color Smear* | 90 ms | 49 ms |
| M_Textures *Folded* with full complexity | 155 ms | 84 ms |
| M_CloudsFX *Psyko* with full complexity | 122 ms | 66 ms |
| M_ChromaSplit with 16 steps | 77 ms | 57 ms |

No effect is slower at its defaults. With one slider at a time at its end, the slowest setting of
all now takes about 110 ms (250 ms before), and 9 take more than 90 ms (37 before).

**Checked for crashes and limits again.**

* About 160,000 renders with random and extreme settings, in a build that checks every
  calculation, found no crash and one kind of broken pixel: a very high Gamma could overflow in
  M_CameraFlare. That's fixed, also in the four other effects with such a control (M_Dissolve,
  M_EditTools, M_LightDissolve and M_Looks).
* Standard mode was now also checked with 16,000 random *combinations* of settings against
  EffectCraft's time and memory limits (past them, EffectCraft drops the effect and it does
  nothing). Ten effects went past them at some extreme combinations. Those now render:
  M_SpeedBlur with tiled or mirrored edges, also on 4K frames, M_Shake with motion blur and
  colours shaken apart, M_BloomGlow with reflected edges on 4K frames, M_CloudsFX *Psyko*,
  M_PrismLens, M_NightSky in small previews, M_SwishPan, M_Dissolve, M_CameraFlare and
  M_Lightning.
* M_Lightning took far too long with tinted Secondary Bolts at high Detail, and M_EmulsionGrain
  needs a third less memory with grain of its own per colour.

**Projects you already have** keep their look. Of 60 random old looks per effect, only two effects
differ by more than one of 255 levels, and by at most 4: M_EdgeBlur (its wide averages are made at
half size) and M_DepthFX (very wide blurs).

New for developers: the helper's `--check <Effect> <folder>` saves the pictures it checks, and
`tools/bench` has `--mix <count> <plugin.wasm>` for random combinations of settings and prints
the memory a plug-in took.

## 1.23.0 — 2026-12-25

**No more crashes and hangs.** Every effect was run with about 3,500 random and extreme settings,
frame sizes, times and pictures (278,000 renders), in a build that checks every calculation. That
found and fixed:

* **M_Glint** could do nothing at all in Standard mode, even at its defaults, on busy pictures or
  small previews: it went over EffectCraft's time limit, and EffectCraft then drops the effect.
* Seven more effects did the same at high settings: M_Blur, M_LightDissolve, M_NoiseWarp,
  M_Sparkles, M_Sharpen, M_SpeedBlur and M_WarpTools. All 64 Standard effects now stay within the
  time limit with any slider at its end.
* M_EmulsionGrain and M_MuzzleFlash crashed with extreme sizes, M_EdgeBlur and M_PaintStyle could
  hang, and very large angles, times and positions could give broken pixels in several effects.
* Large blurs with repeated, tiled or mirrored edges need far less memory (M_Mosaic, M_Zebra,
  M_Dissolve and M_SwishPan could run out of it on 4K frames in Standard mode).

**Slow settings are much faster.** With one slider at a time at its end, in Fast mode at 1080p, 130
settings took more than 90 ms (up to 456 ms); now it's about 40, and none takes more than 200 ms. Some examples: M_TrackedWhip
127 → 34 ms at its defaults, M_SpeedBlur *From - To* 405 → 60 ms, M_Textures with full complexity
456 → 150 ms, M_LensWarp *Puddle* 250 → 30 ms, M_Feedback 139 → 80 ms at its defaults.

**Closer to the effects they stand in for.** About 425 new controls in 61 effects (the guide lists
them under each effect), and newly added effects start with the documented default values: big
seven-sided yellow M_BokehLights, a composited glass facet in M_PrismLens, curved and tapered
M_Lightning, picture-coloured M_NeonEdges, a wider M_BloomGlow, eight-point M_Sparkles, hard-edged
M_NoiseReveal, M_ShapeReveal and M_WipeShapes, a white-to-black M_ColorRamp, a turning M_Kaleido
and others.

**Projects you already have** keep their look, with small exceptions:

* M_Textures and M_CloudsFX at full detail differ in the finest grain, and M_NoiseWarp *Color
  Smear*, M_WarpTools *Echo Repeat* (both above 20 steps) and M_SpeedBlur *From - To* are slightly
  softer.
* M_MotionTransition: the colour fringe of Hyper Push, Hyper Pull and Swish 3D is added after the
  blur.
* M_SpeedBlur *From - To* now moves the picture when a shift is combined with whole turns.
* Projects saved with 1.20 or older don't contain some later controls and take the new default
  values for them: M_BokehLights, M_Sparkles, M_LightDissolve, M_Dust, M_PrismLens, M_MuzzleFlash,
  M_Lightning, M_Luna, M_NightSky, M_GlowFX, M_Dissolve, M_TimeTools and others can look different.
* The included presets keep the look they had.

New for developers: the helper's `--stress` and `--worst`, and `--sweep` in `tools/bench`.

## 1.22.0 — 2026-12-25

**The effects behave much more like the ones they stand in for.** 77 of the 78 effects have new
controls (M_CleanPlate already had all of its own), written from public facts such as control
names, ranges and behaviour, with our own code. The guide lists them under each effect.

* **Light effects** share Threshold Add Color, Light From Alpha, saturation, hue, drifting
  Atmosphere, Light Under Source, Source Brightness, Affect Alpha and the blend modes Screen,
  Add, Difference, Overlay and Multiply. Glows have a width per colour and per direction.
* **Blurs, looks and stylizing effects** share Scale Lights, Offset Darks, Result Saturation and
  Mix With Source. Warps and blurs can tile or mirror the picture past its edges.
* Among the rest: eight-point M_Glint with its own size per direction and colour, shimmering,
  dark and reversed M_LightRays, *From - To* motion and highlight streaks in M_SpeedBlur, flare
  triggers in M_CameraFlare, separate dust, hair, scratch, stain, grain and shake groups in
  M_FilmDamage, a Slices operator in M_GlitchJitter, a second light in M_Lighting, new styles in
  M_PaintStyle, M_EdgeStyle, M_EdgeBlur and M_Zebra.

**Projects you already have can look a little different** in these effects:

* M_BloomGlow and M_NeonEdges: blue spreads further than red (set Width Red, Green and Blue to
  100 % for the earlier look).
* M_LightRays: the rays break into beams (Shimmer 0 % for the earlier look).
* M_Glint: spikes are white at the core and blue at the tips (Red, Green and Blue Length 100 %).
* M_GlowFX: Rainbow and Aura show three colour rings (Color Rings 1 in Rainbow and 0 in Aura for
  the earlier look). Ultra falls off faster (Falloff 0) and Distance uses the colour widths
  above; with those settings both come very close to the earlier look, not exactly.
* M_Dissolve: moved pixels mirror at the frame edge (Wrap: Repeat Edge Pixels), and Digital
  Damage also changes colours (Damage Color Glitches 0 %).
* M_MotionTransition: TV Channel Change rolls, tears and ghosts (those three at 0 %), Hyper Push,
  Hyper Pull and Swish 3D have a colour fringe and bright boost (both 0 %), and Strip Slide and
  Parallax Strips are motion-blurred (Blur 0 %).

Only newly added effects change here: M_Glint starts with eight spikes, M_Defocus with Radius 40,
and M_NoiseWarp, M_LensWarp and M_Kaleido with mirrored edges.

## 1.21.0 — 2026-12-25

**Fast mode renders about 20× faster than Standard.** Inside EffectCraft, one 1080p frame of each
of the 64 effects that run in both modes takes 3.6 s in all, against 72 s (heavy effects 20–65×).

* **Fast** is quicker than it was: 5.2 s → 3.6 s for those 64 effects inside EffectCraft, and
  3.4 s → 1.5 s of computing for all 78. Every effect now runs all its steps on every core, the
  helper works on the frame where EffectCraft put it instead of copying it in and out, large
  blocks of memory are reused, and blurs go through the picture in cache-sized strips.
* The pictures are the same as in 1.20.2: of 92 test frames 88 are identical, M_FlowMotionBlur,
  M_FlowRetime and Pixel Mosh differ by 1/255 at most, and M_TrackedWhip by 7/255 at most (it
  now tracks the motion on a smaller copy of the frame).
* The installer's Enter key picks **Fast**, and updating a Standard install offers to switch.
* **Standard** stays about as slow as it was: M_Mosaic and M_VideoDamage take a third less work,
  M_BokehLights and M_SwishPan a fifth less; M_Sharpen, M_EmulsionGrain and M_LaserBeam take
  11–16 % more; the rest are close to before.
* New for developers: `--check` in the helper, and `tools/bench_effectcraft.py`.

## 1.20.2 — 2026-12-18

* **M_GlitchJitter** twitches on every frame: new **Twitch Every Frame** (on by default) gives
  each frame its own random jolt (slide always 20–100 % of Distance; scale, blur, colour and
  light mostly small with an occasional big one), and the motion blur trails back an eighth
  of the jump (at 180°) instead of smearing across it. Turn it off for the earlier timed,
  eased twitches.

## 1.20.1 — 2026-12-18

* **M_Lighting** Light 3D no longer stalls EffectCraft: 3× faster (3.6 s → 1.2 s a 1080p frame
  in the plug-in sandbox, 15 s → 5 s at 4K). The highlight comes from a table instead of a
  power per pixel, the slopes are read row by row, and the height is blurred as one channel.
  Long renders kept EffectCraft waiting ("waiting for frame renders to stop") until it was
  closed by force.
* Faster: M_DropShadow (40 % less work), M_EdgeStyle (33 %; pencil strokes 25 %), via
  `majestic_core::blur::gaussian1` (single-channel Gaussian) and a row-based Sobel.
* The installer now recommends **Fast** (all effects as one native program, 8× faster or
  more); Standard keeps the slower sandbox.

## 1.20.0 — 2026-12-15

**Every Sapphire "Partly" closed: 39 upgrades and 3 new effects (78 in all). Coverage 296 done,
0 partly, 2 left (Sapphire's effect and transition builders); was 257 / 39 / 2.**

* New: **M_NightSky** (the sky for a place, date and time: about 90 real bright stars, faint
  stars, the Milky Way, glare, streaks, twinkle, time lapse), **M_ColorSpace** (14 colour spaces
  with their published primaries and curves, Bradford adaptation: the OCIO-style transform),
  **M_TrackedWhip** (helper: a whip that follows the shot's optical-flow motion).
* Defocus: bokeh styles (ring, soap bubble, onion rings), oval and roundness, Free Lens with
  light leaks; M_BlowoutFade Iris Defocus (`majestic_core::bokeh`).
* Warps: M_NoiseWarp Double Bubble and Chroma Spread; M_LensWarp Waves 2 and Puddle;
  M_WarpTools Parallax Strips; M_LayerMix Lens Chroma Spread.
* Light: M_GlowFX Aura, Ultra and Halation; M_LightRays from Edges; M_Glint rainbow glare halo;
  M_Lightning several bolts and flicker.
* Stylize: M_PaintStyle Brush Strokes and Cartoon Outline Width; M_EdgeStyle Pencil Strokes and
  Emboss Shiny (`majestic_core::stylize::{orientation, smear}`); M_FilmDamage film look and burn
  kit (fade, softness, vignette, stains, flashes, sprockets, leader marks, grain);
  M_EmulsionGrain per-channel amount and size; M_Mosaic Roman Tile; M_VideoDamage Digital Damage.
* Time: M_TimeTools Jitter Frames, Pixel Mosh and diffusing Trails; M_Feedback Bubble and
  Distort Layer; M_ColorTweak Flicker.
* Transitions: M_Dissolve Film; M_ShapeReveal Diffuse; M_TileScatter Spiral In and Snake;
  M_SwishPan Bounce / Snap, RGB Split, Rotate, Scale.
* 4 new presets (52 in all), 50 new tests.

## 1.19.0 — 2026-12-15

**Partly → Done, batch 1: 13 Sapphire effects upgraded; 2 more effects (75 in all). Coverage 257 done, 39 partly, 2 left (was 244 / 52 / 2).**

* **M_PointGradient** (new): smooth gradient between up to six coloured points (Shepard
  interpolation, softness, size per point, dithered).
* **M_LaserBeam** (new): travelling laser bolt: position along a path, core / edge colours,
  Smooth / Spear / Forward / Backward taper, fades, breakup, dusty atmosphere.
* M_ToneMap **Multitone**: eight colours, each at its own brightness, smooth or hard bands.
* M_Deflicker: **Measure Matte** (alpha or luminance of a layer, invertible) and a **Match
  Layer** mode that copies another layer's flicker.
* M_LayerMix Matte: **edge noise**.
* M_DepthFX: **Bokeh Shape** Disc / Polygon / Kernel Layer (depth-scaled convolution).
* M_Blur **Soft Focus**; M_Kaleido **Polar Wrap**; M_Dissolve **Diffuse**.
* Fix: M_LayerMix Convolve with kernels over 15 px sampled the wrong area (the downsample
  went one level only); `majestic_core::pyramid::down_levels` now goes all the way.
* 3 new presets (48 in all), 16 new tests.

## 1.18.0 — 2026-12-15

**1 more effect (73 in all) and flare tracking; Sapphire coverage 244 done, 52 partly, 2 left (was 238 / 49 / 11).
The 2 left are Sapphire's effect and transition builders.**

* **M_DepthFX** (native helper only, reads a Depth Layer): depth blur (six-size cascade blended
  per pixel, edges repeat), depth defocus (highlight bloom), linear and exponential fog, depth
  glow, depth composite of two layers with their own depth maps; Show Depth.
* **M_CameraFlare**: Track Brightest Spot (the light follows the brightest 8 × 8 block, refined
  to the weighted centre, fading out below Track Threshold).
* M_Luna: calmer relief, clearer seas, softer default glow and halo.
* The helper's `--bench` now serves layer parameters, so M_LayerMix and M_DepthFX are timed.

## 1.17.0 — 2026-12-15

**7 more effects (72 in all) and 2 new modes; Sapphire coverage 238 done, 49 partly, 11 left (was 223 / 48 / 27).
The 11 left need a depth pass, are effect / transition builders, or need Mocha tracking.**

* **M_MatteOps**: shrink / grow a matte by exact pixels (Gaussian + normal-curve threshold),
  edge softness, edge noise, post blur; alpha or luminance; grown edges keep their colour.
* **M_Luna**: a moon with phases (Lommel–Seeliger light, so a full moon is flat-bright), seas,
  crater relief, earthshine, glow, halo and drifting haze.
* **M_PrismLens**: mirrored reflections of the highlights in polygon or ellipse facets: single,
  linear or radial, with size / opacity fades and chromatic fringes.
* **M_LayerMix** (native helper only, reads a Second Layer): 17 W3C blend modes, 12 math
  operations, light wrap / edge flash, lens blur, matte from layer, rack focus, convolve with
  the layer as kernel.
* **M_LutStack** (native helper only): three `.cube` LUTs in a row with strengths and colour
  spaces.
* **M_MoCurves** (native helper only): motion blur from animated scale / rotation / shift,
  read across the shutter with `params_at`.
* **M_CleanPlate** (native helper only): rebuilds a clean background from recent frames.
* New modes: M_GlowFX **Distance** (edge spill with per-channel widths); M_MotionTransition
  **Swish 3D** (perspective swing-away with motion blur).
* `majestic_core::matte` (matte refining, shared by M_MatteOps and M_LayerMix). 24 new tests.

## 1.16.0 — 2026-12-15

**8 more effects (65 in all) and 10 new modes; Sapphire coverage 223 done, 48 partly, 27 left (was 197 / 48 / 53).**

* **M_Lighting**: spot light pool; 3D relief lighting (Lambert + Blinn-Phong on the
  brightness as height).
* **M_BokehLights**: drifting bokeh discs (round or bladed, rim-bright); flashbulbs.
* **M_Caustics**: two moving cellular layers, brightest where their walls cross.
* **M_Dust**: depth-sorted floating motes with wind and glints; video static.
* **M_MuzzleFlash**: core, main flame and jittered prongs, new shape per shot.
* **M_Shape**: SDF rectangle (rounded), ellipse, polygon, star, ring; fill, stroke, feather,
  over / alone / cut out.
* **M_Grunge**: stains, speckles, scratches, dirty edges.
* **M_EditTools** (native helper only): random edits, reverse edits, repair frames, motion
  detect, cut to dissolve, field remove.
* New modes: M_Textures Psyko Blobs and Psyko Stripes; M_WipeShapes Bubbles, Flux and
  Pointalize; M_Kaleido Octagons; M_GlowFX Orthicon; M_EdgeStyle Emboss Glass and Emboss
  Distort; M_PaintStyle Chalk.
* 22 new tests. The project is now a git repository ("Majestic Effects").

## 1.15.0 — 2026-12-14

**6 more effects (57 in all) and new modes; Sapphire coverage 197 done, 48 partly, 53 left (was 154 / 45 / 99).**

* **M_LightDissolve** (transition): glow, glare, glint, rainbow glint, rays, edge rays, lens
  flare, light leak, flashbulbs, zap, film burn.
* **M_MotionTransition** (transition): card flip (closed-form perspective), film roll, TV
  channel change, strip slide, parallax strips, hyper push, hyper pull, flutter cut.
* **M_Defocus**: Vogel-spiral bokeh (round or bladed), highlight boost, prism, tilt-shift with
  an exactly sharp focus band.
* **M_EdgeBlur**: guided-filter edge-aware blur, edge blur, deband with dither.
* **M_WarpTools**: corner pin (Heckbert square-to-quad homography), 3D perspective tilt,
  transform, repeat (tile/mirror), stretch edges, infinite zoom.
* **M_Zebra**: zebra stripes (mono or colour), hotspots, bad colours, chroma clamp.
* **M_Dissolve** gains Bubble, Pixel Sort, Digital Damage, Pixel Mosh and Paint (16 styles).
* **M_EdgeStyle** gains Edges in Direction and Double Edges.
* `majestic_core::stylize` now holds the Kuwahara filter and pixel sorting (shared).
* 22 new tests.

## 1.14.0 — 2026-12-14

**8 more effects (51 in all); Sapphire coverage 154 done, 45 partly, 99 left (was 119 / 39 / 140).**

* **M_PaintStyle**: oil (Kuwahara filter from box means by running sums), cartoon (smoothed,
  banded, outlined), crosshatch, etching.
* **M_Textures**: plasma, moire, loops, spots, tiles, weave, chroma spiral, micro, neurons,
  folded (domain warping), flux, noise emboss, noise paint; generator composite modes.
* **M_CloudsFX**: four-colour, perspective (to a horizon), psychedelic, vortex clouds.
* **M_Aurora**: curtains of rays from a waving edge, noise worked out once per column.
* **M_Scramble**: diffuse, tile scramble, strip slide.
* **M_VintageColor**: two-strip, three-strip, bleach bypass, cross process, dog vision, sepia.
* **M_Deflicker** (native helper only): remove flicker against the surrounding frames, or
  match a reference frame; one gain or per channel.
* **M_Feedback** (native helper only): echo tunnels of earlier frames, zoomed, turned,
  hue-shifted, decaying.
* 29 new tests.

## 1.13.0 — 2026-12-14

**8 more effects (43 in all); Sapphire coverage 119 done, 39 partly, 140 left (was 88 / 33 / 177).**

* **M_Dissolve** (transition): crossfade, blur, luma (darks or lights first), speckle, static,
  pixelate, waves, vortex, puddle, distort, shake; exact at 0 and 100 %.
* **M_WipeShapes** (transition): wedge, double wedge, four wedges, rings, dots, Voronoi cells,
  noise blobs, plasma, moire, weave, stripes, with softness and a coloured edge line.
* **M_SwishPan** (transition): whip pan in any direction, motion blur following the easing
  curve's speed.
* **M_Lightning**: midpoint-displacement bolts with branches, anti-aliased core and pyramid
  glow, new shapes Speed times a second.
* **M_Sparkles**: twinkling stars anywhere or on highlights, spikes, colour variety.
* **M_Grid**: lines, dots, both or a checkerboard, turned and placed.
* **M_LightLeak**: drifting coloured Gaussian blooms from the frame edges, computed at quarter
  size.
* **M_DropShadow**: soft shadow from the alpha, direction, distance, softness, spread.
* 29 new tests.

## 1.12.0 — 2026-12-14

**8 more effects (35 in all); Sapphire coverage 88 done, 33 partly, 177 left (was 60 / 31 / 207).**

* **M_Blur**: Gaussian blur with aspect, per-channel blur, chroma-only blur (brightness stays
  sharp).
* **M_Sharpen**: unsharp mask with threshold, luma-guided median (3 × 3 / 5 × 5), band pass.
* **M_Glint**: star glints from highlights (1–16 spikes, length, falloff, tint or rainbow),
  anamorphic streaks; long spikes gathered on a smaller copy, keeping their light.
* **M_GlowFX**: rainbow halos, ring glows, glowing darks, noisy glows (on the shared pyramid
  glow).
* **M_FilmDamage**: scratches that hold their place, dust, hairs, flicker, gate weave.
* **M_VideoDamage**: VHS (colour bleed by running sums, tracking tears, jitter, noise), TV
  (static, ghost, rolling bar), scan lines (mono option), JPEG (real 8 × 8 DCT with the
  standard quantisation tables at a chosen quality, 8 / 16 / 32 px blocks).
* **M_PixelSort**: runs within a brightness range sorted by brightness, hue or saturation,
  four directions, max run length.
* **M_TimeTools** (native helper only, served by Standard's helper too): trails (add, maximum,
  behind, blend), RGB time offset, freeze frame, reverse, time average, time displace
  (brightness or slit-scan by position).
* `majestic_core::blur::gaussian_edges`: a Gaussian blur with repeated edges, shared.
* 45 new tests.

## 1.11.0 — 2026-12-14

**8 new effects (27 in all).**

* **Names.** The category in Effects & Presets is *Majestic VFX*; the installer is
  `Install Majestic VFX.cmd` (and `Start EffectCraft with Majestic VFX.cmd`,
  `Uninstall Majestic VFX.cmd`); the presets are "Majestic VFX - …"; the curve editor is under
  Window ▸ Majestic VFX and File ▸ Scripts ▸ Majestic VFX; the helpers are
  `effectcraft-helper-majestic(-time).exe`; the package is `MajesticVFX-1.11.0-Windows`.
* **New effects** (WebAssembly plug-ins in Standard, and in the Fast helper):
  * **M_ColorTweak**: hue, saturation, brightness, gamma, channel swap, posterize, solarize,
    threshold, invert.
  * **M_ToneMap**: monochrome, duotone, tritone, quadtone, pseudo colour.
  * **M_LensWarp**: bubble, vortex, fish-eye, polar, waves, ripples, magnify.
  * **M_Kaleido**: radial, triangles (three-mirror reflection group), squares, diamonds.
  * **M_HalfTone**: dots, lines, rings; one ink, CMY or picture colours.
  * **M_Mosaic**: squares (exact cell averages), hexagons, fly's eye (squares, hexagons,
    circles), grout gaps.
  * **M_EdgeStyle**: edges, coloured edges, emboss, emboss colour, sketch.
  * **M_Shake**: seeded smooth camera shake (position, rotation, zoom), scale to hide edges.
* **`SAPPHIRE COVERAGE.md`**: all 298
  Sapphire effects from the public Sapphire 2027 After Effects index, each marked done (60),
  partly (31) or left (207), with the Majestic VFX effect that covers it.
* 43 new tests.

## 1.10.3 — 2026-12-03

**M_GlitchJitter twitches all the time.** In 1.10.2 each twitch lasted 3 frames and the
picture sat still until the next one, so about 6 frames in 10 didn't move.

* **Twitch Length** defaults to **0 = Auto**: each twitch lasts one and a half cells, so the
  next one always snaps in before the last has settled. With the defaults, over 20 s no frame
  is still and more than two thirds are over 30 % of Distance away. A number of frames (1–60)
  still gives separate twitches with still gaps, as before.
* The glitch presets use Auto too (they set 2–4 frames before).
* Every frame now does work, so the effect costs what a twitching frame costs all the time
  (about 40 ms at 1080p with every operator on); turn off the operators you don't need.
* 20 tests (1 new): with the defaults it never stops twitching.

## 1.10.2 — 2026-12-03

**M_GlitchJitter: Slide on top, Amounts up to 100 %, and it keeps twitching.**

* **Slide comes first** in Effect Controls (Slide, Slide: Amount %, Speed %, Seed, Axes,
  Distance, …), above the master Amount and Speed. Parameters are matched by id, so saved
  projects keep their values.
* **Every operator's Amount % goes 0–100** (was 0–400); the master Amount already did.
* **Slide: Amount % sets the strength exactly.** Every slide goes its full Distance × Slide
  Amount (it used to be a random half to all of that): 100 % = 150 px, 50 % = 75 px, 0 % = no
  slide.
* **It keeps twitching.** *Chance %* defaults to 100 (was 80), and each twitch lands in the
  first half of its cell, so the gaps stay even (at 4 a second, at most about 12 frames; the
  pauses of half a second and more are gone). The glitch presets no longer lower Chance.
  An M_GlitchJitter already on a layer keeps the Chance it has: set it to 100 there.
* 19 tests (2 new): Slide Amount 100/50/0 % gives the full, half and no Distance, and every
  twitch moves; the Slide controls come first.

## 1.10.1 — 2026-12-02

**M_GlitchJitter: Slide jumps left/right and up/down, and the effect is about 4× lighter.**

* **Slide: Axes** (new, first in Slide): *Left/Right and Up/Down* (default: each twitch picks
  one at random), *Left/Right*, *Up/Down*, or *Direction (angle)* (the old behaviour, where
  Direction and Random Direction apply). **Distance** defaults to 150 px (was 40) and every
  twitch is at least half its full size (was 35 %), so slides read as jumps, not wobbles.
* **Speed** (1080p, every operator twitching, before → after, average / worst frame):
  all operators 156 / 507 ms → 40 / 102 ms; Slide 48 / 340 → 11 / 38; Scale 75 / 206 →
  20 / 45; Blur 24 / 69 → 6 / 29; Color and Light 11 / 22 → 1.5 / 5.
  * A slide left/right or up/down is streaked in one pass from running sums along the rows
    (columns are turned into rows and back), whatever its length; it used to take up to 24
    resampled pictures, three reads each with RGB split.
  * Scale (and slides at an angle) take at most 8 samples, one per 3 px of movement, read
    row by row (each output row blends two source rows once), and Scale no longer drags the
    slide's RGB split along with it.
  * Blur runs at half resolution past σ 1.5 px and a quarter past 6 px, small blurs use a
    direct multi-threaded kernel, and the glow threshold is applied as it reads.
  * Frames with nothing twitching return at once, untouched, and Blur, Color and Light change
    the frame in place instead of copying it.
* **Glitch Slide RGB** preset: Distance 220, chance 70 %.
* 17 tests (4 new): slides go left, right, up and down; an up/down slide moves rows and
  streaks them; the running-sum streak equals 400 averaged resamples; a quiet frame is left
  untouched.

## 1.10.0 — 2026-12-02

**M_GlitchJitter twitches.** It used to fire on a fixed beat and hold each jolt for the whole
beat, which read as regular blinking. Now it behaves like a twitch: a random value at a random
moment, eased in and out.

* **Timing.** Each operator's time is cut into cells of `1 / speed` s, each holding one twitch
  (with probability *Chance*) at a random moment inside it, lasting *Twitch Length* frames.
  It snaps in over the first quarter and eases out (`smoothstep`) over the rest. Random sizes
  are at least 35 % of full, so no twitch is a non-event (50 % since 1.10.1).
* **Per-operator Amount %, Speed % and Seed** under the master Amount and Speed. *Operators
  Together* shares one timing.
* **Motion blur** (on, 180°): Slide and Scale are evaluated across the shutter and the
  resampled pictures averaged, as many samples as the movement is pixels long (up to 24).
* **Slide**: *Tendency* (which way it prefers), *Random Direction* (turns each twitch), RGB
  split. **Scale**: *Random Anchor* (punches from a random point). **Blur**: transfer modes
  (Normal, Add, Screen, Lighten) with a *Threshold*, and repeated edges, so the frame's border no
  longer fades. **Color**: *Colorize* towards a colour on top of the hue shift. **Time**: jumps
  up to *Max Frames* back and/or forward (was: only the neighbouring frame).
* **Helper only**, because Time now reads frames several frames away. Standard's helper serves
  it, and installing removes the old `M_GlitchJitter.wasm`. Saved projects keep the values of
  the parameters that still exist (Decay is gone). The helper's neighbouring-frames path
  (WebAssembly ABI 2 emulation) is removed: nothing uses it now.
* **Presets**: Glitch Jitter, Glitch Burst and Glitch Slide RGB remade, plus Glitch Punch and
  Glitch Time Skip (40 presets).
* 13 tests: irregular timing, the attack and release, speed and chance, per-operator and
  together timing, tendency, motion-blur streaks, RGB split, time jumps within Max Frames,
  light, colorize, blur modes, repeatability.

## 1.9.1 — 2026-12-02

Updates that actually arrive, and lighter M_FlowRetime frames.

* **Why M_FlowRetime didn't play.** The EffectCraft on this machine was still running the 1.8.0
  helper from 27 November: no installer run since then had gone through, so 1.8.1's fix for
  frames getting slower further into a clip (and everything since) never arrived. With 4K
  footage at Full resolution each frame took 1–2 s, and EffectCraft caches before it plays,
  so playback seemed stuck.
* **`Start EffectCraft with Majestic.cmd`** (new): updates Majestic in the mode that is
  installed, with no questions, then starts EffectCraft. Also `install.ps1 -Update` and
  `-Launch`.
* **The installer explains a refusal.** With EffectCraft open it says in red that nothing was
  installed. Majestic helper processes left running without EffectCraft (after a crash) no
  longer block an install: they are stopped.
* **Helper image transfers through a memory map** (`memmap2`, MIT/Apache-2.0): each image is
  copied straight between the exchange file and pixel memory on every core. At 4K, writing a
  frame back went from about 100 ms to 20 ms.
* **M_FlowRetime copies less**: fetched source frames are used as they arrive, and a whole source
  frame becomes the output without a copy. At 4K the helper's part of a frame went from
  0.30–0.37 s to about 0.2 s on whole frames, and from 0.86–1.08 s to about 0.75 s on in-betweens
  (about 0.35 s of that is EffectCraft producing the two source frames).
* Measured on a 1080p H.264 clip in EffectCraft 0.26.0: every pass after the first plays from
  the cache at 30 fps. For 4K footage, preview at Half resolution.

## 1.9.0 — 2026-12-02

**M_Looks**, a look-building effect, and a table of what every effect is closest to.

* **M_Looks** (helper only). Twenty-two tools in five stages that run in the order light meets
  them:
  * Scene: Light Spot, Skin Soften.
  * Filter: Mist, Grad Filter, Color Temp.
  * Optics: Vignette, Chromatic Aberration, Lens Distortion, Edge Blur, Halation.
  * Capture: Exposure, Highlight Roll-off, Film Curve, Grain.
  * Grade: Lift Gamma Gain, Curves, Hue/Saturation, Color Range, Contrast, Teal & Orange,
    Sharpen, LUT.

  Each tool has On, Strength and Order, each stage an on/off, and the effect a Mix. Stages
  1–4 work in linear light and Grade on encoded values (*Footage: Linear* for linearized
  projects). Tools that are off cost nothing, the per-pixel tools run fused in one pass, and
  blurs run on the resolution pyramid. The LUT tool reads 1D and 3D `.cube` files
  (tetrahedral interpolation, cached until the file changes). The stages and tools have our
  own names and code; the maths of each is at the top of `effects/looks/src/lib.rs`. 42 tests.
* **10 looks** as presets: M_Desert Gold, M_Night Teal, M_Bleached Memory, M_Warm 16mm, M_Soft
  Mist, M_Steel Blue, M_Faded Polaroid, M_Neon Noir, M_Golden Hour, M_Clean Punch.
* **The installer prints a table** after installing: each Majestic effect and the better-known
  effect it is closest to (Sapphire, ReelSmart Motion Blur, Twixtor, Twitch, Magic Bullet
  Looks, Flow), with who makes it. Effects left out by `-NoHelper` / `-NoPanel` are marked.
  `-List` prints the table alone. The names are shown for comparison only; nothing of those
  products is used.
* **Installer and build.** The Standard helper now serves every helper-only effect (M_Looks
  too), by a flag rather than "time effects". Look presets are installed and removed by their
  exact names, and left out with `-NoHelper`. `build.ps1` also checks that every effect has a
  row in the table and that the look presets match the installer's list.
* **Core.** A `text` parameter kind (plug-in API 2, helpers only), passed through the helper's
  `texts`, and the 1024-parameter limit of API 2 in `validate`.

## 1.8.2 — 2026-12-01

M_FlowMotionBlur no longer overloads EffectCraft. A 4K preview piled up renders that took
about 2.6 s each, until EffectCraft hung on closing and was ended.

* **Faster helper I/O (all helper effects).** Every frame the helper read from EffectCraft's
  exchange file was copied three times on one core: a read, a byte-by-byte conversion to
  floats, and a copy even when no resampling was needed. Results went back the same way. Now
  images are read and written straight into and out of pixel memory, an image already on the
  render's grid is used as it is, and the resampling that is needed runs on every core. At 4K
  that is several hundred milliseconds less per M_FlowMotionBlur frame (three images in, one
  out).
* **Vector Detail is a pixel budget above 1080p.** Full, Half and Quarter still mean full,
  half and quarter resolution of the frame, but the vectors are refined at no more than about
  1080p, 960 × 540 and 480 × 270 pixels. A 4K frame's tracking now costs what a 1080p frame's
  does, instead of four times more. Frames up to 1080p are unchanged. Applies to
  M_FlowRetime too.
* **Blur samples scale with the frame.** The motion-path blur takes one sample per pixel of
  streak up to 1080p, and on larger frames one per as many pixels as keep the same look (two
  at 4K), instead of four times the samples. Frames up to 1080p are unchanged.
* **Motion Paths** (new, last parameter of M_FlowMotionBlur): *Curved* (default, as before)
  reads both neighbouring frames; *Straight* reads only the next one and mirrors its motion,
  which saves one of the frames EffectCraft has to render per frame, the biggest single cost
  at 4K.
* The flow cache keeps less: 192 MB of pyramids and 320 MB of flows.
* Measured in EffectCraft 0.26.0, 4K comp, M_FlowMotionBlur at its defaults, frames rendered
  one after another: 2.6 s → about 1.8–2.2 s per Full-resolution frame and 0.97 → about 0.5 s
  at Half (the machine varied by ±20 % between runs). Of the Full figure, about 1.4 s is
  EffectCraft itself (the frame and its two neighbours), and the helper's own part went from
  2.0 s to 0.7 s (`--bench 3840 2160`). Quitting while a preview was rendering took 12 s with
  1.8.0 and 1–6 s now.

## 1.8.1 — 2026-12-01

M_FlowRetime is much lighter and previews properly.

* **No more slowdown further into the clip.** In Speed mode each frame read the speed from
  EffectCraft once per frame from the start of the source, about half a millisecond each, so
  a frame one minute in spent almost a second on that alone, and two minutes in over a
  second and a half. Playback crawled and seemed not to preview. Now the speed is read once per
  8 frames, and frame by frame only in blocks where it changes, so ramps, eases and holds are
  integrated exactly as before. A frame costs the same at any time.
* **Work is kept between frames.** A new `majestic_core::flowcache` keeps feature pyramids and
  flows, looked up by a hash of the source pixels and the settings, within 256 + 512 MB. At
  50 % every second output frame reuses the pair of source frames the previous one tracked
  (1080p: about 55 ms instead of 160 ms), at 25 % three in four. M_FlowMotionBlur reuses two of
  the three pyramids each frame needs.
* **Faster flow.** The gradient and solve steps of the optical flow, the grey feature picture,
  the vector limit, the edge-padded copies and the retime's motion field now run on every core.
  The results are bit for bit the same (the helper's `--bench` output hashes are unchanged).
* **Quicker previews.** *Vector Detail* now counts from the frame being rendered, as every
  other size does. So a Half-resolution preview works the vectors out at a quarter of the cost
  it had. Full-resolution renders are pixel-identical.
* Measured at 1080p in EffectCraft, M_FlowRetime at 50 %, Motion Flow, one frame 50 s in:
  508 → 414 ms at Full, 190 → 126 ms at Half. Of the Half figure, about 90 ms is EffectCraft
  rendering and sending the source frame (with Nearest Frame, which does no flow, a frame
  takes 89 ms). The helper's own work per frame went from 195 to 100 ms at Full (`--bench`).

## 1.8.0 — 2026-11-27

M_EaseGraph opens with a key, starts on your keys' curve, and keeps only your curves.

* **Open it with a key.** The installer also puts M_EaseGraph in **File ▸ Scripts ▸ Majestic**,
  where EffectCraft lets a script take a keyboard shortcut (Edit ▸ Keyboard Shortcuts, search
  *M_EaseGraph*). Select keyframes, press the key, and it opens as a floating window. With an
  M_EaseGraph already open, docked or floating, the key makes that one read the selected keys
  instead of opening another: a script can't drive another script's window, so it leaves a
  request in `app.settings` that each open M_EaseGraph checks 5 times a second (an
  `app.scheduleTask` task, which stops when the window closes). The keyframe right-click menu
  is EffectCraft's own and scripts can't add to it, so a key is the nearest a plug-in can get.
* **Opens on the selected keys.** However it is opened, it shows the curve of the selected
  keyframes, as Read Keys does (and keeps Easy Ease when nothing is selected).
* **My curves only.** The 34 built-in curves are gone: the library, now **My curves**, holds only
  the curves you save, and starts empty with a hint. No group filter. Curves saved with 1.7.0
  are kept, even under a name a built-in curve had. Saving under an existing name says
  *Updated*. `tools/fit_eases.py`, which fitted the built-in curves, is removed.
* **Shift snaps to the nearer line.** Shift while dragging used to put the first handle on the
  bottom line and the second on the top one. Now either handle goes flat on whichever line is
  nearer: y = 0 when the pointer is below the middle (y < 0.5), else y = 1.
* **Apply is yellow**: drawn by the panel (`onDraw`), lighter under the pointer and darker while
  pressed, and still a button.
* **Tests.** `M_EaseGraph.tests.jsx` has 46 checks (the snapping and the saved-curve loading are
  new; the fits of the removed curves are gone). `tools/test_ease_graph.py` adds Shift on both
  lines for both handles, the yellow Apply, the empty library, reading the keys on opening and
  a second run while open. `tools/test_ease_graph_gui.py` gives the File ▸ Scripts entry a real
  key and presses it, floating and docked, with real Shift-drags and a click on the yellow
  Apply.

## 1.7.0 — 2026-11-27

**M_EaseGraph**, a curve editor for keyframe easing, as a dockable panel (Window ▸ Majestic ▸
M_EaseGraph.jsx).

* **Graph.** Drag the two handles of the curve between two keys. Shift keeps a handle flat (an
  ease), Ctrl mirrors the other handle (a symmetric curve), Alt snaps to 0.05. Overshoot above
  and below the keys works (Back, Anticipate, Overshoot). An optional speed curve is drawn too.
* **Apply** eases the selected keyframes of every selected property, In-Out, In or Out, in one
  undo step: scaled to each segment, per dimension (Scale, colours), along the motion path
  (Position) and as overall progress (shapes). Linear is applied as Linear interpolation.
  Roving keys are skipped and counted. **Live** applies after every change. **Read Keys** takes
  the curve of eased keys back into the editor.
* **Bezier field**: the curve as x1, y1, x2, y2, to copy, or paste one in (a CSS
  `cubic-bezier()` works too). The readout gives the same curve as influence and speed.
* **Library** of 34 thumbnails: Linear, ease strengths, Snap Out, Anticipate, Overshoot, and the
  In / Out / In-Out forms of Sine, Quad, Cubic, Quart, Quint, Expo, Circ and Back, fitted to the
  textbook formulas by `tools/fit_eases.py` (our own fit, not copied values). Filter by group;
  click to load, double-click to apply. Your own curves (**Mine**: Save, Rename, Delete) and the
  panel's options are kept with `app.settings`, so they last between launches and updates.
* **Installer.** Both modes copy the panel to `Scripts\ScriptUI Panels\Majestic` in EffectCraft's
  settings folder; `-NoPanel` leaves it out; uninstall removes it (your saved curves stay).
* **Tests.** `panels/M_EaseGraph.tests.jsx` (67 checks in EffectCraft's script engine: the
  conversions, the fits against their formulas, and real keys on Rotation, Opacity, Scale and
  Position), `tools/test_ease_graph.py` (the panel driven through `scriptui.*`: drags, typing,
  the library, Live, saving), `tools/test_ease_graph_gui.py` (docked in the desktop app, real
  mouse input, screenshots).
* The effects are unchanged (their version number follows the pack's).

## 1.6.0 — 2026-11-26

Time effects on adjustment layers, and an installer that sets everything up by itself.

* **M_FlowMotionBlur on adjustment layers.** EffectCraft gives an adjustment layer no frames
  at other times: its input is the composition below, rendered for the current time only. So
  no effect on one can see motion, and 1.5.0 left the picture unchanged there. M_FlowMotionBlur
  gains **Motion Source**, a layer parameter. Pick the clip, and the motion is tracked on that
  layer's own frames (EffectCraft's `layer_input`) and blurs the adjustment layer's picture.
  It matches the effect applied to the clip itself to within resampling (mean 0.012 / 255 in
  the live test). Without a Motion Source on an adjustment layer, the effect says so on itself
  (⚠ in Effect Controls) instead of doing nothing silently.
* **M_FlowRetime** gains **Source Layer** in the same way: on an adjustment layer it shows the
  chosen clip retimed.
* **M_FlowMotionBlur moves into the helper.** Layer parameters need plug-in API 2, which
  WebAssembly plug-ins can't declare, so the effect has no `.wasm` any more. It is about 25×
  faster than the plug-in was: 0.29 s per 1080p frame instead of 7 s. Frames beyond 4K UHD are
  tracked one pyramid level coarser (`flow::MAX_FLOW_PIXELS`). The 1.5.0 plug-in failed on very
  large working frames ("frame too large for a 32-bit plug-in").
* **Installer.**
  * Standard installs 16 plug-ins and the **time helper**
    `effectcraft-helper-majestic-time.exe`, which serves M_FlowMotionBlur and M_FlowRetime.
    It no longer asks a Y/N question.
  * Both modes set `EFFECTCRAFT_HELPERS=1` for the Windows user, so EffectCraft starts the
    helper when it opens and every effect is there without Effect ▸ Scan for Effect Helpers.
    `-NoAutoStart` skips it. Uninstall removes it when no other helper is left.
  * Updating from 1.5.0 removes `M_FlowMotionBlur.wasm` and the retime helper.
  * `-NoHelper` replaces `-NoRetime` (still accepted).
  * The installer finds EffectCraft in Program Files too (for a portable install's settings
    folder).
* **Projects.** 1.5.0 projects open unchanged: the effect ids and existing parameters are the
  same, and the new layer parameters default to None. A 1.5.0 project that used
  M_FlowMotionBlur needs the helper, which both install modes now include.
* **Core.** `params::Kind::Layer` (manifests switch to API 2 when they have one),
  `TimeHost::layer_at`, and `Error::Message`, which the helper shows on the effect.
* **Tools.** `tools/make_presets.py` and `tools/smoke.ps1` find `effectcraft-cli.exe` in
  Program Files as well as the per-user folder. The Smooth Motion Blur preset is made with
  the helper.

## 1.5.0 — 2026-11-26

Three time effects, built on optical flow and EffectCraft's access to other frames. Existing
effects and presets are unchanged, so 1.4.0 projects open unchanged.

* **M_FlowMotionBlur** (`com.majestic.flowmotionblur`): automatic motion blur. Dense optical
  flow to the previous and next frames, rescaled to one frame of motion, then each pixel is
  averaged along its own path while a virtual shutter is open (Shutter Angle 0–1440°). Vector
  Detail, Vector Smoothness, Motion Limit, Edges, and a Motion Vectors view. A WebAssembly
  **ABI 2** plug-in (EffectCraft passes it the neighbouring frames) and in the helper. About
  7 s per 1080p frame in the interpreter, 0.19 s in the helper.
* **M_FlowRetime** (`com.majestic.flowretime`): slow motion, speed ramps and freeze frames.
  Speed mode integrates a keyframeable Speed % (trapezoid rule over one-frame steps, reading the
  speed with `params_at`); Source Frame mode takes the frame number directly. In-betweens by
  Nearest Frame, Frame Blend or Motion Flow, which warps both neighbouring frames part of the
  way with the Super SloMo intermediate-flow approximation and weights them by a
  forward-backward visibility check. Optional motion blur at the new speed. It reads frames at
  any time (`input_at`), which only helpers can, so it is **helper only**: about 0.23 s per
  1080p in-between.
* **M_GlitchJitter** (`com.majestic.glitchjitter`): random jolts on a beat. Seeded hashes of
  the time slot decide which operators fire: Blur (with aspect), Color (hue rotation about the
  grey axis), Light (exposure in stops), Scale, Slide (with RGB split) and Time (previous or
  next frame), with a master Amount, Rate, Chance, Decay and Operators Together. ABI 2
  plug-in and helper.
* **Core.**
  * `flow.rs`: pyramidal Lucas–Kanade optical flow with box-filtered window sums, a relative
    Tikhonov term, a per-level 3 × 3 vector median (column-sorted median of nine) and bilinear
    upsampling; shared frame pyramids; the motion-path blur; a vector colour wheel. Points a
    warp reads from outside the other frame add no temporal difference, so the frame border
    doesn't invent motion.
  * `time.rs`: neighbouring frames (`Neighbours`, EffectCraft's neighbour times) and the
    `TimeHost` trait for effects that read frames and parameters at any time.
  * `abi.rs`: `export_effect2!` and `render_entry2` for WebAssembly ABI 2 (`ec_render2`).
* **Helper.**
  * Serves the three new effects. During a render it asks EffectCraft for `input_at` and
    `params_at`, and serves any `render` or `padding` that EffectCraft sends while it waits
    (nested up to 16 deep).
  * Frames from `input_at` are resampled onto the render's grid as EffectCraft does for
    plug-ins, so helper and plug-in see the same neighbours.
  * Installed as `effectcraft-helper-majestic-retime.exe` it offers M_FlowRetime alone.
  * Protocol tests run against a scripted EffectCraft (`cargo test` in `helper/`).
* **Installer.**
  * Standard installs 17 plug-ins and, unless you answer N or pass `-NoRetime`, the retime-only
    helper.
  * Fast installs the helper with all 18 effects.
  * Uninstall removes both helper names.
* **Presets.** Six new presets, 38 in all: Smooth Motion Blur, Glitch Jitter, Glitch Burst,
  Glitch Slide RGB, Slow Motion 50% and Speed Ramp. The last two are made with the helper.
* **Tools.**
  * `tools/bench` runs ABI 2 plug-ins, with shifted neighbour frames.
  * `tools/smoke.ps1` and `tools/check_presets.py` cover the time effects on moving text.
* **Inspiration.** RE:Vision Effects' RSMB and Twixtor, and Video Copilot's Twitch, as public
  descriptions of what such tools do. The names, code and maths are our own, from the published
  techniques credited in the source comments: Lucas & Kanade; Bouguet's pyramidal tracker; Sun,
  Roth & Black's median filtering; Jiang et al.'s Super SloMo.

## 1.4.0 — 2026-11-26

Phase 5 of the Majestic pack: acceleration, presets and a one-step installer. No effect's look
or parameters changed, so 1.3.0 projects open unchanged.

* **Fast mode: a native helper.** EffectCraft gives plug-ins no GPU interface (WebAssembly runs
  in its wasmi interpreter, and external helpers exchange CPU frames). So the acceleration is
  `effectcraft-helper-majestic.exe`, an EffectCraft external effect helper (protocol 1). It
  links the same 15 effect crates and is described by the same manifests, with the same ids.
  * Renders a 1080p frame of all 15 effects at their defaults in about 0.46 s on 12 threads
    (1.1 s on one), against about 20 s in the interpreter.
  * Output is identical to the plug-ins (within 1/255 after 8-bit rounding), and a project
    saved with one opens with the other.
  * BloomGlow, NeonEdges and directional SpeedBlur with transparent edges ask EffectCraft for
    padding, so their light and streaks can spread past the layer's box. The padding is as far
    as their radius reaches, capped at 2048 px.
  * A render that panics returns an error for that frame instead of stopping the helper.
  * `--bench [W H]` times every effect and prints a checksum of the result. `--list` and
    `--version` are also available.
* **Core: `par` module.** Row-band threading with `std::thread::scope`. Each band covers whole
  rows and the per-pixel arithmetic is unchanged, so results are bit-identical at any thread
  count. It is serial in WebAssembly and for small images, and `MAJESTIC_THREADS` sets the
  thread count.
  * Used by the separable blurs, the pyramid's down- and up-sampling, and the per-pixel loops
    of every effect except SpeedBlur's directional pass, which writes along slanted lines.
* **32 animation presets** (`dist\Majestic-Presets`, `Majestic - *.ecpreset`): dissolves, burns,
  irises, wipes, tile breaks, shatter, flash and defocus transitions, plus looks and
  backgrounds such as Glow Pulse, Neon Title, Old Film, Glitch Hit, Zoom Punch In, Heat Haze,
  Light Sweep, God Rays and Sunset Gradient.
  * `tools/make_presets.py` builds each one in EffectCraft and saves it with
    `anim.savePreset`.
  * `tools/check_presets.py` applies them all and renders a contact sheet.
  * Effects that move pixels use Repeat Edge Pixels, so the frame edges don't go dark.
* **One-step installer.** Double-click `Install Majestic.cmd` (or run `install.ps1`):
  * **Standard** installs the WebAssembly plug-ins into `<settings>\Plug-ins`.
  * **Fast** installs the helper into `<settings>\helpers`. You can opt in to
    `EFFECTCRAFT_HELPERS=1` so it starts with EffectCraft.
  * Both modes copy the presets. Switching modes removes the other kind, because both
    register the same ids.
  * `Uninstall Majestic.cmd` removes only Majestic's own files.
  * It follows `EFFECTCRAFT_CONFIG_DIR`, portable installs and `EC_PRESETS_DIR`, and refuses
    to run while EffectCraft is open.
* `build.ps1` builds the helper too. `build.ps1 -Package` makes `dist\Majestic-1.4.0-Windows`
  and its `.zip`, with `READ ME FIRST.txt`.
* `tools/smoke.ps1 -Helper` runs the smoke test through the helper: 2.1 s instead of 15.7 s.

## 1.3.0 — 2026-11-16

Phase 4 of the Majestic pack: four transitions, each driven by a keyframeable **Transition
Completion** (0–100 %). 0 % leaves the layer untouched and 100 % makes it fully transparent,
exactly, at any settings. Keying 100 → 0 brings a layer in instead of taking it out.

* **M_ShapeReveal**: linear, clock, circle, diamond, rectangle and star irises, blinds and
  checkerboard wipes. Feather and edge width are in pixels for every shape, converted with
  the gradient of each shape's reveal value. The star is an exact star polygon with straight
  sides. Options for reverse and an antialiased edge line. About 0.5 s per 1080p frame.
* **M_NoiseReveal**: a dissolve through fractal gradient noise mapped through the normal CDF
  (a tabulated error function), so coverage falls evenly with progress. Optional linear or
  radial sweep. Edge styles: None, Glow, or Burn (charring plus an ember line), following the
  layer's alpha. Evolves over time. About 1.2 s per 1080p frame.
* **M_TileScatter**: a square-tile grid on whole pixels, with start times from direction,
  random, or distance from a centre, plus randomness and tile duration. Motions are shrink,
  fade, fall, flip (a card squash with shading) and scatter. Tiles are drawn through their
  inverse affine map, sampled inside their own rectangle, with exact affine edge
  antialiasing. Tiles at rest are copied. About 0.4 s per 1080p frame.
* **M_BlowoutFade**: Flash, Defocus, or both:
  * Flash: an eased exposure ramp in stops, with a pyramid bloom of the light pushed past
    white and a wash-out to a flash colour.
  * Defocus: a Gaussian blur grown over the transition, run on the resolution pyramid so its
    cost doesn't depend on the radius.
  * The fade begins at a chosen Fade Start.
  * About 0.8–1.8 s per 1080p frame.
* Core: a `transition` module with the shared threshold reveal. Its padded margin keeps the
  feather and edge bands entirely off the layer at 0 % and 100 %.
* `tools/smoke.ps1` renders the four transitions half way through. The README documents
  every transition parameter and explains how to transition in versus out.

## 1.2.0 — 2026-11-16

Phase 3 of the Majestic pack: a procedural lens flare and two generators.

* **M_CameraFlare**: a procedural lens flare with a tabulated glow profile, star rays
  (windowed Lorentzian lines), an anamorphic streak, a dispersive halo ring, and seeded ghosts.
  The ghosts are round or 5–8-blade aperture shapes along the axis through the lens centre,
  with dispersion. Flicker uses smooth value noise. About 1 s per 1080p frame.
* **M_ColorRamp**: linear, radial, conical, diamond and reflected gradients with two or three
  colour stops interpolated premultiplied, smooth easing, repeat/mirror, offset and TPDF
  dither. About 0.5 s per 1080p frame.
* **M_PatternMaker**: clouds, turbulence, ridges, marble and wood from fractal gradient noise
  evaluated a row at a time, plus cells and cracks from Worley noise with per-row point caches
  and per-run candidate pruning. Octaves fade out before they alias, and everything evolves
  over time. About 1.3–2.5 s per 1080p frame.
* Core: a `fill` module (Replace / Fill Layer Shape / Multiply / Screen / Overlay
  compositing and triangular dither) shared by the generators, plus fast `sin_turns` and
  `atan2_turns` approximations.
* Every plug-in now reports version 1.2.0 (1.1.0 had still reported 1.0.0).
* The README covers all eleven effects. `tools/smoke.ps1` renders all of them, putting light
  effects on adjustment layers and generators on solids.

## 1.1.0 — 2026-11-16

Phase 2 of the Majestic pack: five new effects in the **Majestic** category.

* **M_SpeedBlur**: directional, zoom and spin blur with centred or trailing smear and
  transparent or repeated edges. Directional blur uses running sums, so its cost doesn't
  depend on length (about 1.4 s per 1080p frame). Zoom and spin use polar rings and rays and
  take about 3.5 s.
* **M_NoiseWarp**: turbulent or swirling (curl-noise) displacement from fractal gradient
  noise, with evolution, speed, offset and seed (about 1.8 s per 1080p frame).
* **M_EmulsionGrain**: film grain with size, colour amount, a shadow/highlight response,
  per-frame or still noise and a seed.
* **M_LensVignette**: a smooth or natural (cos⁴) lens falloff with size, feather,
  roundness, centre and colour. Negative amounts brighten.
* **M_NeonEdges**: glowing outlines from luminance or alpha edges, in a neon colour or the
  picture's own, over a dimmed background.
* Core: shared `glow` and `noise` modules, a faster bilinear sampler, and colour parameters
  clamped so extreme values stay finite.
* `tools/smoke.ps1` now covers all eight effects.

## 1.0.0 — 2026-11-16

First release: Phase 1 of the Majestic pack, three EffectCraft WebAssembly plug-ins in the
**Majestic** category.

* **M_BloomGlow**: soft-knee bright pass, 1–6 summed Gaussian glow layers computed on a
  resolution pyramid, tint, saturation, Screen/Add, Glow Only output.
* **M_ChromaSplit**: RGB channel offset plus radial lens-style chromatic aberration (red/blue
  or green/magenta), transparent or repeated edges, mix.
* **M_LightRays**: rays from a point, cast by bright areas, the layer's alpha or the whole
  image, with length, decay, colour, Add/Screen and Rays Only output.
* Tuned for EffectCraft's plug-in interpreter: about 2–3 s per 1080p frame at the defaults.
* Unit tests and golden-image tests for every effect; `build.ps1`, a CLI smoke test
  (`tools/smoke.ps1`) and an interpreter benchmark (`tools/bench`).
