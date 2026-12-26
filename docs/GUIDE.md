# Majestic VFX: the full guide

A pack of 78 light, colour, stylize, distort, film, generator, transition and time effects for
[EffectCraft](https://github.com/storytold/effectcraft), built as EffectCraft WebAssembly
plug-ins. They appear in **Effects & Presets** under the **Majestic VFX** category.

How it compares with Boris FX Sapphire, effect by effect:
[SAPPHIRE COVERAGE.md](../SAPPHIRE%20COVERAGE.md).

| Effect | What it does |
|---|---|
| **Light** | |
| **M_BloomGlow** | Camera-style bloom: a soft-knee threshold picks the bright parts, several blur sizes add up to a tight core and a wide haze, then it's tinted and laid over with Screen or Add. |
| **M_LightRays** | Light rays streaming away from a point, cast by the bright areas, the layer's shape, the whole image or its edges, with length, decay and colour. |
| **M_NeonEdges** | Glowing neon outlines from the picture's edges (brightness or shape), in a neon colour or the picture's own, over a dimmed or black background. |
| **M_Glint** | Star glints, rainbow glints, anamorphic streaks and rainbow glare halos from highlights. |
| **M_GlowFX** | Rainbow, ring, dark, noisy, orthicon, distance, aura, ultra (stretched, after-glow, streaks) and film-halation glows. |
| **M_PrismLens** | Prismatic lens reflections: one facet, a line or a ring of polygon or ellipse facets with chromatic fringes. |
| **M_CameraFlare** | A procedural lens flare: glow, star rays, anamorphic streak, halo ring and aperture-shaped ghosts along the lens axis, with colour dispersion and flicker; can track the brightest spot by itself. |
| **Color and stylize** | |
| **M_ColorTweak** | Hue, saturation, brightness, gamma, channel swap, posterize, solarize, threshold, invert and brightness / colour flicker in one effect. |
| **M_ToneMap** | Gradient maps by brightness: monochrome tint, duotone, tritone, quadtone, pseudo colour or an 8-colour multitone. |
| **M_HalfTone** | Printing screens: dots, lines or rings, in one ink, CMY or the picture's colours. |
| **M_Mosaic** | Square or hexagon mosaics, fly's-eye lens grids and lit Roman tiles with grout and cracks. |
| **M_EdgeStyle** | Edge detection, coloured edges, emboss (grey, colour, glass, shiny), pencil sketch and contour-following pencil strokes. |
| **M_Kaleido** | Mirror kaleidoscopes: radial wedges, triangles, squares, diamonds, octagons or a polar wrap. |
| **M_Zebra** | Zebra stripes, hotspots, out-of-range colours, chroma clamp. |
| **M_PaintStyle** | Oil (Kuwahara), cartoon with thick outlines, brush strokes along the forms, crosshatch, etching and chalk looks. |
| **M_Scramble** | Diffuse, tile scramble and strip slide. |
| **M_VintageColor** | Two- and three-strip film colour, bleach bypass, cross process, dog vision, sepia. |
| **M_PixelSort** | Glitch-art pixel sorting by brightness, hue or saturation along rows or columns. |
| **M_FilmDamage** | Old film: scratches, dust, hairs, flicker, gate weave, stains, light-leak flashes, sprockets, leader marks, fade, softness, vignette and grain. |
| **M_VideoDamage** | VHS bleed and tracking, TV static and rolling bar, scan lines, real JPEG blocks, digital damage (block shifts, pixelation, codec noise, inversion, flow). |
| **Blur and distort** | |
| **M_Defocus** | Lens defocus with shaped bokeh (flat, ring, soap bubble, onion rings, oval), highlight discs, prism split, tilt-shift and free lens. |
| **M_EdgeBlur** | Edge-aware (guided filter) blur, edge blur and deband. |
| **M_WarpTools** | Corner pin, perspective, transform, repeat, stretch edges, infinite zoom, parallax strips. |
| **M_Blur** | Gaussian blur with aspect, per-channel blur, colour-only blur, or soft focus. |
| **M_Sharpen** | Unsharp mask, speck-removing median, band-pass detail. |
| **M_SpeedBlur** | Motion blur: directional, zoom or spin, centred or trailing. |
| **M_NoiseWarp** | Turbulent, swirling or double-bubble displacement from fractal noise, with chroma spread, evolving over time (heat haze, water, smoke, dream warps). |
| **M_ChromaSplit** | Colour fringing: an RGB channel offset (the "glitch" look) plus lens-style chromatic aberration that grows towards the frame edges. |
| **M_LensWarp** | Bubble, vortex, fish-eye, polar, waves, double waves, ripples, raindrop puddle and magnify warps. |
| **M_Shake** | Smooth random camera shake: position, rotation and zoom, seeded and repeatable. |
| **Film and lens** | |
| **M_EmulsionGrain** | Film grain: soft, sized, partly coloured, per-channel amount and size, strongest in the mid-tones like real film, new every frame or still. |
| **M_LensVignette** | A lens vignette: darkens, tints or brightens towards the edges, with a smooth or natural (cos⁴) falloff. |
| **Generators** | |
| **M_Textures** | Thirteen animated procedural textures. |
| **M_CloudsFX** | Four-colour, perspective, psychedelic and vortex clouds. |
| **M_Aurora** | Northern-lights curtains. |
| **M_Lighting** | A spot light pool, or 3D relief lighting of the picture. |
| **M_BokehLights** | Drifting bokeh discs and camera flashbulbs. |
| **M_Caustics** | Moving underwater caustic light. |
| **M_Dust** | Floating dust motes, or video static. |
| **M_MuzzleFlash** | Procedural muzzle flashes. |
| **M_Shape** | Rectangles, ellipses, polygons, stars and rings with fill and stroke. |
| **M_Grunge** | Stains, speckles, scratches and dirty edges. |
| **M_Luna** | A moon with phases, seas and craters, earthshine, glow, halo and passing haze. |
| **M_Lightning** | Electric bolts with branches and glow, one or many at once, crackling and flickering over time. |
| **M_LaserBeam** | A travelling sci-fi laser bolt with core and edge colours, tapered shapes, breakup and dusty haze. |
| **M_Sparkles** | Twinkling star sparkles, everywhere or on highlights. |
| **M_Grid** | Line, dot and checkerboard grids. |
| **M_LightLeak** | Drifting coloured film light leaks. |
| **M_DropShadow** | Soft drop shadows from the layer's shape. |
| **M_ColorRamp** | Gradients: linear, radial, conical, diamond or reflected, two or three colours, repeat or mirror, dithered against banding. |
| **M_PointGradient** | A smooth gradient between up to six coloured points. |
| **M_NightSky** | The night sky for a place, date and time: real bright stars, faint stars, the Milky Way, glare and twinkle. |
| **M_PatternMaker** | Procedural textures: clouds, turbulence, ridges, marble, wood, cells and cracks, toned between two colours and evolving over time. |
| **Composite and matte** | |
| **M_MatteOps** | Shrink, grow, soften, roughen and blur a matte (alpha or luminance). |
| **M_LayerMix** | Combines the layer with a second layer: 17 blend modes, 12 math operations, light wrap, lens blur, matte, rack focus, convolve. Native helper only. |
| **Transitions** | |
| **M_Dissolve** | Dissolves: crossfade, blur, luma, speckle, static, pixelate, waves, vortex, puddle, distort, shake, bubble, pixel sort, digital damage, pixel mosh, paint, diffuse, film. |
| **M_LightDissolve** | Dissolves through light: glow, glare, glints, rays, edge rays, lens flare, light leak, flashbulbs, zap, film burn. |
| **M_MotionTransition** | Card flip, film roll, TV channel change, strip slide, parallax strips, hyper push and pull, flutter cut, swish 3D. |
| **M_WipeShapes** | Wedge, ring, dot, cell, blob, plasma, moire, weave and stripe wipes. |
| **M_TrackedWhip** | A whip pan that follows the shot's own camera move (optical-flow tracking). Native helper only. |
| **M_SwishPan** | A whip pan with speed-matched motion blur, bounce or snap easing, RGB split, rotation and scale. |
| **M_ShapeReveal** | Geometric wipes (with an optional diffused edge): a line, a clock hand, an iris (circle, diamond, rectangle, star), blinds or a checkerboard, with feather and an edge line. |
| **M_NoiseReveal** | An organic dissolve in cloudy noise patches, optionally sweeping across or out from a point, with a glowing or burning edge. |
| **M_TileScatter** | The layer breaks into tiles that shrink, fade, fall, flip or scatter away one after another, along a direction, at random, from or to the centre, spiralling in or snaking. |
| **M_BlowoutFade** | The layer over-exposes into a glowing flash of light, goes out of focus (soft or through a lens iris), or both, while it fades away. |
| **Time** | |
| **M_FlowMotionBlur** | Automatic motion blur: tracks how every pixel moves between the neighbouring frames (optical flow) and blurs it along its own path, with a shutter angle. Works on adjustment layers through *Motion Source*. |
| **M_FlowRetime** | Slow motion, speed ramps and freeze frames, with in-between frames made by optical flow (or frame blending). Native helper only. |
| **M_TimeTools** | Trails (also diffusing), RGB time offset, freeze frame, reverse, time average, time displace, jitter frames and pixel mosh. Native helper only. |
| **M_Deflicker** | Removes or matches brightness and colour flicker, measured inside a matte, or copies another layer's flicker. Native helper only. |
| **M_Feedback** | Video-feedback tunnels from earlier frames, bubbling or distorted by a lens layer. Native helper only. |
| **M_EditTools** | Random and reverse edits, frame repair, motion detect, cut to dissolve, field remove. Native helper only. |
| **M_MoCurves** | Motion blur from animated scale, rotation and shift keyframes, read across the shutter. Native helper only. |
| **M_CleanPlate** | Rebuilds a clean background from recent frames (the colour closest to a screen colour). Native helper only. |
| **M_DepthFX** | Depth blur, defocus, linear and exponential fog, depth glow and depth composite from a depth-map layer, with disc, polygon or any-picture bokeh. Native helper only. |
| **M_GlitchJitter** | Twitches at random moments: slides with RGB split and motion blur, scale punches from a random point, blur and glow, colour, light flashes and jumps to other frames, each operator with its own amount, speed and seed. Native helper only. |
| **Looks** | |
| **M_Looks** | A whole look from a stack of 22 tools in five stages (Scene, Filter, Optics, Capture, Grade): exposure, mist, halation, film curve, grain, lift / gamma / gain, curves, a `.cube` LUT and more, with 10 looks to start from. Native helper only. |
| **M_ColorSpace** | Colour space conversion: sRGB, Rec.709, Rec.2020, P3, ACEScg, ACES2065-1, LogC3, S-Log3, V-Log, Log3G10, Cineon. |
| **M_LutStack** | Up to three `.cube` LUTs in a row, each with its own strength. Native helper only. |

It also comes with **52 animation presets** (burns, dissolves, irises, tile breaks, flashes,
glows, film looks, glitches, slow motion, backgrounds), **10 M_Looks looks**, **M_EaseGraph**, a dockable curve editor
for keyframe easing (drag the curve, apply it to keys, keep the curves you like; see
[below](#m_easegraph-the-curve-editor)), and an optional **Fast mode**: all the effects as one
native program that renders about 20× faster.

Every parameter is an ordinary EffectCraft property, so it can be keyframed, linked with
expressions and saved in `.ecproj` projects. Points are in layer pixels, sizes follow the
preview resolution, and everything works in 8, 16 and 32 bpc projects.

All the code is original. It uses standard, publicly documented image-processing techniques,
and the source comments explain each one. The comments at the top of each effect's `src/lib.rs`
walk through its maths.

## Install

**One step:** close EffectCraft, double-click **`Install Majestic VFX.cmd`** and press Enter (Fast).
Or start EffectCraft with **`Start EffectCraft with Majestic VFX.cmd`**: it updates Majestic VFX first (in
the mode already installed; from Standard it offers Fast) and then opens EffectCraft, so Majestic VFX is always the
latest build. Use the copy at the top of the repository: the `dist\MajesticVFX-x.y.z-Windows`
folders hold older versions, and their installers would put an older Majestic VFX back.
Then start EffectCraft. All 78 effects are in **Effects & Presets ▸ Majestic VFX**, the presets
under **\* Animation Presets** (all named *Majestic VFX - …*) and the curve editor in **Window ▸
Majestic VFX ▸ M_EaseGraph.jsx** (docked) and **File ▸ Scripts ▸ Majestic VFX ▸ M_EaseGraph.jsx**
(floating; give it a key, see [below](#m_easegraph-the-curve-editor)). There are no other
questions, and no scan to run.

The installer works from the release folder (`dist\Majestic VFX-1.10.0-Windows`, or the `.zip` next to
it) or straight from this repository after `.\build.ps1`. It offers two modes:

| | Standard (1) | Fast (2) |
|---|---|---|
| What | 64 WebAssembly plug-ins (`M_*.wasm`), plus a helper (`effectcraft-helper-majestic-time.exe`) for M_FlowMotionBlur, M_FlowRetime, M_GlitchJitter, M_TimeTools, M_Deflicker, M_Feedback, M_EditTools, M_LayerMix, M_LutStack, M_MoCurves, M_CleanPlate, M_DepthFX, M_TrackedWhip and M_Looks | one native helper with all 78 effects, `effectcraft-helper-majestic.exe` |
| Goes to | `%APPDATA%\EffectCraft\Plug-ins` and `helpers` | `%APPDATA%\EffectCraft\helpers` |
| Speed (one 1080p frame of each of the 64 effects that run in both, inside EffectCraft) | about 72 s | about 3.6 s, using every core |
| Starts | by itself, every time EffectCraft opens | by itself, every time EffectCraft opens |
| Runs | inside EffectCraft's sandbox (the time helper as a normal program) | as a normal program |

Both register the same effects (same ids and parameters), so a project made with one opens with
the other, and the installer removes the other kind when you switch. Both modes copy the 52
presets and the 10 looks to `Documents\EffectCraft\Presets` and the M_EaseGraph panel to `%APPDATA%\EffectCraft\Scripts\ScriptUI
Panels\Majestic VFX` (the Window menu) and `%APPDATA%\EffectCraft\Scripts\Majestic VFX` (File ▸ Scripts). **Fast** is the recommended choice: the still-frame
effects get about 20× faster inside EffectCraft (heavy ones 20–65×; light ones less, as EffectCraft needs about 40 ms to hand a frame over). **Standard** keeps everything inside EffectCraft's sandbox, at
the sandbox's speed.

**Fourteen effects run in a helper in either mode.** M_FlowMotionBlur, M_FlowRetime,
M_GlitchJitter, M_TimeTools, M_Deflicker, M_Feedback, M_EditTools, M_MoCurves, M_CleanPlate and M_TrackedWhip read frames or parameters at any time (the Flow effects, on adjustment layers, M_LayerMix and M_DepthFX read another
layer's frames), which EffectCraft only offers to helpers, and M_Looks and M_LutStack read `.cube` LUT files,
which a WebAssembly plug-in can't. So Standard also installs a copy of the helper named
`effectcraft-helper-majestic-time.exe` (the name is from when it served the time effects only),
which offers just those fourteen (pass `-NoHelper` to have no native program at all, and none of
the fourteen). Installing removes the `M_GlitchJitter.wasm` older versions put in Plug-ins.

**After installing**, the installer prints a table of every effect and the better-known effect
it is closest to (see [Similar effects](#similar-effects)); `.\install.ps1 -List` prints it
without installing.

**If EffectCraft is open, nothing is installed** (EffectCraft holds the plug-ins and the helper
open): the installer says so in red. A Majestic VFX helper left running after EffectCraft was ended
(for example by a crash) is stopped by the installer.

**Helpers start by themselves.** EffectCraft starts helpers when it opens only if the Windows
user environment variable `EFFECTCRAFT_HELPERS=1` is set; otherwise **Effect ▸ Scan for Effect
Helpers** starts them, once per session. The installer sets it, so every effect is there as soon
as EffectCraft opens. It is EffectCraft's own switch and starts **every** helper you have
installed, not only Majestic VFX's. `-NoAutoStart` leaves it alone; uninstalling removes it again
when no other helper is left.

**Updating** needs nothing special: run the installer again. From 1.5.0 it also replaces
`M_FlowMotionBlur.wasm` (the effect is now in the helper) and the 1.5.0 retime helper.

From PowerShell:

```powershell
.\install.ps1 -Mode Standard
.\install.ps1 -Mode Fast
.\install.ps1 -Uninstall           # or double-click "Uninstall Majestic VFX.cmd"
```

`-NoPresets` leaves the presets out, `-NoPanel` the M_EaseGraph panel (both places), `-NoHelper` the time
helper of Standard mode, and `-NoAutoStart` the `EFFECTCRAFT_HELPERS` setting. The installer follows EffectCraft's own folder rules
(`EFFECTCRAFT_CONFIG_DIR`, a portable EffectCraft's `EffectCraftData`, `EC_PRESETS_DIR`). It
only adds, replaces or removes files with Majestic VFX's names, and it asks you to close EffectCraft
first. Restart EffectCraft after installing or updating.

**By hand**, if you prefer: Effect ▸ Install Effect Plug-in… for each `.wasm` in `dist\MajesticVFX`
(delete an older copy from `Plug-ins` first: EffectCraft won't install over one), or Effect ▸
Load Effect Plug-in… to try them in one session without installing. For the time effects, copy
`dist\MajesticVFX-Helper\effectcraft-helper-majestic.exe` into `%APPDATA%\EffectCraft\helpers` as
`effectcraft-helper-majestic-time.exe` and choose Effect ▸ Scan for Effect Helpers.

## Using the effects

Select a layer, then double-click the effect in **Effects & Presets ▸ Majestic VFX**. Which layer to
use depends on the effect:

* **Light effects** (BloomGlow, LightRays, NeonEdges, CameraFlare) look good on white text over
  black. Their light can only reach as far as the layer's buffer, so for light that fills the
  frame, put them on an **adjustment layer** above the text or footage.
* **Blurs and warps** work on any layer.
* **Grain and vignettes** need a picture under them: apply them to footage or a solid, or to an
  adjustment layer above everything to treat the whole composition.
* **Generators** (ColorRamp, PatternMaker) fill the layer. Put them on a **solid** for a
  full-frame background, or set **Composite** to *Fill Layer Shape* on a text layer to fill the
  letters.
* **Transitions** (ShapeReveal, NoiseReveal, TileScatter, BlowoutFade) are driven by
  **Transition Completion**: at 0 % the layer is untouched, at 100 % it's fully transparent,
  so whatever is under it shows through. Keyframe it:
  * to take a layer **out**, key 0 % where the transition starts and 100 % where it ends;
  * to bring a layer **in**, key 100 % first and 0 % at the end. The same transition runs
    backwards and builds the layer up.

  For a cut between two shots, put the transition on the upper one and take it out over the
  lower one. To transition the whole composition at once, apply it to an **adjustment layer**
  on top.
* **Time effects** (FlowMotionBlur, FlowRetime, GlitchJitter's Time operator) read the layer's
  other frames. Apply them to **footage or a precomp**, or to an **adjustment layer** with the
  clip picked in the effect's layer menu: *Motion Source* in M_FlowMotionBlur, *Source Layer*
  in M_FlowRetime. EffectCraft gives an adjustment layer no frames at other times. The effect
  then tracks the chosen clip's own frames and applies the result to the picture below, so it
  lines up when the clip fills the composition (as footage usually does). Until you pick one,
  the effect leaves the picture alone and shows why (⚠ after its name in Effect Controls; hover
  for the message). GlitchJitter's Time operator has no layer menu and does nothing on an
  adjustment layer. Motion made by a layer's own Position keyframes is applied after its
  effects, so the effects don't see it; precompose such a layer first (or move it with a
  Transform effect above the time effect).

### Controls that many effects share

They sit at the end of an effect's list and mean the same everywhere. At their defaults they do
nothing and cost no time.

**Light effects** (glows, glints, rays, flares, leaks, lightning, sparkles, stars and so on):

| Parameter | Default | |
|---|---|---|
| Threshold Add Color | black | Raises the threshold for a colour only. Blue here keeps a blue sky from glowing. |
| Light From Alpha | 0 % | Lets the layer's shape cast light as if it were white, whatever its colours are. |
| Light Saturation, Light Hue Shift | 100 %, 0° | Correct the light's colour, not the picture's. |
| Atmosphere | 0 % | Puts drifting haze in the light. Frequency, Detail, Speed and Seed shape it. |
| Light Under Source | 0 % | 100 % shows the light behind the layer only. |
| Source Brightness | 100 % | Dims the picture under the light. |
| Affect Alpha | 100 % | How much the light makes transparent areas visible. |
| Blend Mode | Screen | Screen, Add, Difference, Overlay or Multiply. |

**Glows** also have **Width X / Y** (how far the glow spreads across and down) and **Width Red /
Green / Blue** (100, 120 and 140 %). Blue reaching further than red gives a glow a warm core and
a cool haze; set all three to 100 % for an even one.

**Blurs, looks and stylizing effects**: **Scale Lights** and **Offset Darks** change the
result's highlights and shadows, **Result Saturation** its colour, and **Mix With Source** blends
the original back in.

**Wrap** (or *Edges*) decides what comes in from outside the frame when a picture moves:
*No* (nothing), *Tile* (the picture again) or *Reflect* (mirrored, without a seam).

### M_BloomGlow

| Parameter | Default | |
|---|---|---|
| Threshold | 50 % | Brightness where the glow starts. Up to 400 %, so a 32 bpc project can bloom only its over-range highlights. |
| Soft Knee | 30 % | Width of the smooth transition around the threshold. 0 is a hard cut-off. |
| Brightness From | Brightest Channel | Brightest Channel lets every vivid colour glow. Luminance follows perceived brightness, so saturated blue barely glows. |
| Radius | 200 px | How far the widest glow layer reaches. |
| Blur Layers | 4 | How many glow sizes add up, each half the size of the next. |
| Wide Halo Strength | 100 % | Weight of each wider layer relative to the previous one. Lower gives a tight glow, higher a big haze. |
| Intensity | 2 | Overall glow brightness. |
| Tint | white | Multiplies the glow's colour. |
| Glow Saturation | 100 % | 0 makes the glow grey; above 100 % makes it more vivid. |
| Blend Mode | Screen | Screen never goes past white. Add is physically right for light and keeps over-range values in 32 bpc. |
| Output | Composite | Glow Only outputs just the glow, for compositing it yourself. |

**Added in 1.22:** Width X/Y and Width Red/Green/Blue, the shared light controls and more blend
modes.

**Added in 1.23:** Edges (Fade Out / Reflect); Output "Bright Areas Only".

### M_LightRays

| Parameter | Default | |
|---|---|---|
| Source Point | layer centre | Where the light comes from. Rays stream away from it. |
| Ray Length | 50 % | Each bright pixel streaks outward to `distance / (1 − length)` from the source. |
| Intensity | 3 | Ray brightness. |
| Ray Color | white | Multiplies the rays' colour. |
| Rays From | Bright Areas | Bright Areas uses pixels above the Threshold. Layer Shape (Alpha) makes the layer's outline radiate in the Ray Color. Whole Image streaks everything. |
| Threshold | 50 % | For Bright Areas: brightness where rays start. |
| Decay | 40 % | 0 gives even rays to their full length; 100 % makes them fade quickly. |
| Blend Mode | Add | Add or Screen over the picture. |
| Output | Composite | Rays Only outputs just the rays. |

Tip: on a text layer, the default Source Point (the layer's anchor) sits on the text's
baseline. Drag it above or into the text for the classic look.

**Added in 1.22:** Light/Dark rays, Shimmer (amount, frequency, speed, seed), Length Red/Green/Blue,
Reverse Rays, Bias Outer Bright, Blur Rays, Use Source Color.

**Added in 1.23:** Ray Twist, Dark Rays Color, Blur Across/Down, Shimmer Turn, Edge Thickness,
Output "Ray Source Only".

### M_NeonEdges

| Parameter | Default | |
|---|---|---|
| Edges From | Luminance | Luminance finds every brightness edge. Alpha (Shape) outlines only the layer's shape. |
| Edge Threshold | 10 % | Gentler edges than this are ignored. |
| Edge Width | 2 px | Width of the bright line. |
| Color From | Picture | Picture takes each outline's colour from the brighter side of the edge. |
| Neon Color | cyan | The line and glow colour. |
| Core Intensity | 1 | Brightness of the sharp line. |
| Glow Radius | 150 px | How far the glow around the lines reaches. |
| Glow Intensity | 2 | Brightness of the glow. |
| Background | 100 % | How much of the original picture stays under the neon. 0 gives neon on black. |
| Blend Mode | Screen | Add or Screen. |

**Added in 1.22:** Output (with glow / edges only), Edges Smooth, widths per colour and X/Y, the
shared light controls and more blend modes.

### M_CameraFlare

Sizes are relative to the frame (1/1000 of its diagonal at Size 100 %), so the flare keeps its
proportions in any composition.

| Parameter | Default | |
|---|---|---|
| Light Position | upper left | Where the light is. It may be outside the frame. |
| Lens Center | layer centre | The ghosts line up on the line from the light through this point, and swing across the frame as the light moves. |
| Brightness | 100 % | Overall brightness. |
| Size | 100 % | Scales every element. |
| Light Color | warm white | Colour of the glow, rays, halo and ghosts. |
| Glow | 100 % | The bright core and soft haze around the light. |
| Star Rays | 6 | Number of diffraction spikes. 0 turns them off. |
| Ray Length / Ray Strength | 100 % | Length and brightness of the spikes. |
| Rotation | 15° | Turns the spikes and the aperture shape. |
| Anamorphic Streak | 40 % | Brightness of the horizontal line through the light. |
| Streak Length | 100 % | Its length. |
| Streak Color | blue | Its colour. |
| Halo | 30 % | Brightness of the thin ring around the light. |
| Ghosts | 100 % | Brightness of the reflections along the lens axis. |
| Ghost Count | 7 | How many ghosts. |
| Aperture Shape | 6 Blades | Round, or a polygon with 5–8 blades: the shape of the ghosts. |
| Color Dispersion | 50 % | Rainbow fringes on the halo and ghosts. |
| Seed | 1 | A different layout of ghosts and ray lengths. |
| Flicker | 0 % | Random brightness dips over time. |
| Flicker Speed | 8 /s | How fast it flickers. |
| Blend Mode | Add | Add or Screen. |
| Output | Composite | Flare Only outputs just the flare. |
| Track Brightest Spot | off | The light follows the brightest spot of the picture by itself (8 × 8 blocks, refined to their weighted centre) instead of Light Position. |
| Track Threshold | 60 % | Below this brightness the flare fades out (over 10 %). |

Tip: animate **Light Position** (or link it to a tracked point) and the ghosts move on their
own, like a real lens.

**Added in 1.22:** Flicker Randomness (0 = regular beat), Flare Gamma, Hotspot Color/Size, Ray
Thickness, Other Brightness/Color/Width (halo, streak, ghosts), Relative Height, Blur Flare, edge
triggers (Edge Brightness, Size, Zone, Falloff, Shift Out, Stays Outside), centre triggers (Center
Brightness, Size, Radius, Falloff), Track Shift X/Y, Track Color. Saturation, hue and atmosphere
come from the shared light controls.

**Added in 1.24:** Track Spots (a flare on each of up to 4 brightest spots), Track Blur % (softens
the picture before looking for spots, so small glints are passed over).

### M_SpeedBlur

| Parameter | Default | |
|---|---|---|
| Blur Type | Directional | Directional, Zoom (radial, towards or away from the Center) or Spin (around the Center). |
| Length | 40 px | Directional: how far the picture moves while the shutter is open. |
| Direction | 90° | Directional: 0° is up, 90° is right. |
| Center | layer centre | Zoom and Spin: the centre. |
| Zoom Amount | 20 % | Zoom: how much the picture scales during the exposure. |
| Spin Angle | 10° | Spin: how far it turns during the exposure. |
| Smear | Centered | Centered blurs both ways; Trailing only behind the motion. |
| Edges | Reflect | Good for footage that fills the frame. Use Transparent for logos, text and other small layers. |
| Mix | 100 % | Blend with the original. |

**Added in 1.22:** Highlight Streaks % + Streak Threshold %, Streak Blend (Add/Screen), Streaks Over
(Blurred/Sharp Picture). Directional: Shift, Red/Green/Blue Length % and Shift, Streak Shape
(Box/Triangle/Gauss). From - To moves the picture between two places, sizes and turns while the
shutter is open.

**Added in 1.23:** Output Black And White.

**Added in 1.24:** Vertical Edges (Same As Edges / Transparent / Repeat / Tile / Reflect).

### M_NoiseWarp

| Parameter | Default | |
|---|---|---|
| Warp Style | Turbulent | Turbulent pushes the picture along the noise. Swirling (curl noise) makes eddies that never bunch up. |
| Amount | 25 px | Typical displacement. |
| Size | 120 px | Size of the largest noise features. |
| Complexity | 1 | Number of noise octaves (fractional values blend in smoothly). |
| Roughness | 50 % | Strength of each finer octave. |
| Evolution | 0° | Moves through the noise: one turn is one full change. |
| Evolution Speed | 0.3 /s | Turns of Evolution per second, for automatic animation. |
| Offset | 0, 0 | Pans the noise. |
| Random Seed | 0 | A different noise pattern. |
| Edges | Reflect | Use Repeat Edge Pixels for footage that fills the frame. |

**Added in 1.22:** Amount X/Y, Red/Green/Blue Amount, Rotate Warp Direction, Picture
Zoom/Rotate/Shift, Edges Tile/Reflect, Size X, Flow Speed X/Y, Second Size (Double Bubble), style
"Color Smear" (steps, amount, From zoom/rotate/shift, three colours).

**Added in 1.23:** Smear Center, Smear Brightness, Smear White Balance, Second Complexity and Second
Seed (Double Bubble).

**Added in 1.24:** Vertical Edges ("Same as Edges" by default; also for Color Smear).

### M_ChromaSplit

| Parameter | Default | |
|---|---|---|
| Offset Distance | 0 px | Moves red one way and blue the other by this much. |
| Offset Angle | 90° | Direction of the offset: 0° is up, 90° is right. |
| Aberration Center | layer centre | Centre of the lens aberration. |
| Fringe Size | 8 px | How far the colours separate at the farthest corner. Negative swaps the colours. |
| Edge Falloff | 2 | How the fringe grows with distance from the centre: 1 is linear, higher keeps the middle cleaner. |
| Spectrum | Red / Blue | Red / Blue gives red–cyan and blue–yellow fringes. Green / Magenta moves green against red and blue. |
| Edges | Reflect | Keeps the borders of footage free of coloured gaps. Use Transparent for logos, text and other small layers. |
| Mix | 100 % | Blend with the original. |

**Added in 1.22:** Red/Green/Blue Shift Extra %, Rotate Shift (a lens fringe becomes a swirl),
Amount X/Y %, Brightness Warp and its Smoothness (colours bend along the picture's own edges),
Spectrum Steps (rainbow smear); Edges gains Tile and Reflect. Default render costs about 10 % more
than 1.21.0.

**Added in 1.23:** Spectrum Color 1-3.

### M_EmulsionGrain

| Parameter | Default | |
|---|---|---|
| Amount | 30 % | Grain strength. |
| Grain Size | 1.2 px | Size of the grain clumps. |
| Color Grain | 40 % | 0 is grey (luminance) grain; 100 % lets each channel vary on its own. |
| Shadows | 60 % | Grain strength in the dark tones. |
| Highlights | 40 % | Grain strength in the bright tones (mid-tones are always 100 %). |
| Animation | Every Frame | Still keeps the same grain on every frame. |
| Random Seed | 0 | A different grain pattern. |

**Added in 1.22:** Midtones, Midtone Position % + Red/Green/Blue move, Octaves, Grain Tint, Hold
Frames.

**Added in 1.23:** Mono Size, Mono Octaves.

### M_LensVignette

| Parameter | Default | |
|---|---|---|
| Amount | 50 % | How strongly the edges fade to the Color. Negative values brighten the edges instead. |
| Size | 75 % | Where the vignette is half strength, as a share of the centre-to-corner distance. |
| Feather | 60 % | Width of the transition (Smooth falloff). |
| Roundness | 50 % | 0 follows the frame's shape; 100 % is a circle. |
| Center | layer centre | Centre of the vignette. |
| Falloff | Smooth | Natural Lens uses the cos⁴ law of real lenses: no hard edge, gently darkening from the centre. |
| Color | black | The colour the edges fade to. |

**Added in 1.22:** Width, Height, Rotate, Squareness, Edge Blur, Source Brightness, Combine
(Composite, Vignette Only, Inverted, Add, Screen, Multiply).

**Added in 1.23:** Blur Inside, Smooth Curve, Combine "Subtract Inverted".

### M_ColorRamp

| Parameter | Default | |
|---|---|---|
| Shape | Linear | Linear, Radial, Conical (a sweep around the start), Diamond or Reflected (linear, both ways from the start). |
| Start Point / End Point | top / bottom centre | Where the gradient starts and ends. For Radial, Conical and Diamond the start is the centre and the end sets the size or starting angle. |
| Start Color / End Color | white / black | The two ends. Colours with transparency fade without darkening. |
| Use Middle Color | off | Adds a third colour stop. |
| Middle Color / Middle Position | magenta / 50 % | The middle stop and where it sits. |
| Interpolation | Linear | Smooth eases into and out of each stop. |
| Repeat | None | Repeat starts again after the end; Mirror bounces back and forth with no seams. |
| Offset | 0 % | Shifts the gradient (animate it to scroll a repeating ramp). |
| Dither | 100 % | Fine noise of about one 8-bit step that hides banding. Set to 0 in 32 bpc projects. |
| Composite | Replace | See below. |
| Opacity | 100 % | Blend with the original layer. |

**Added in 1.22:** Inner Radius %, Relative Width % (radial/diamond ellipses), Swap Colors,
Brightness %, Offset Darks %, Saturation %, Hue Shift, Grain %, Background Brightness %; Composite
gains Add and Difference.

**Added in 1.23:** Middle Color 2 and 3 with positions.

### M_PatternMaker

| Parameter | Default | |
|---|---|---|
| Pattern | Clouds | Clouds, Turbulence (billowy folds), Ridges (sharp bright crests), Marble, Wood, Cells or Cracks. |
| Size | 200 px | Size of the largest features. |
| Detail | 5 | Number of octaves of finer detail (fractional values blend in smoothly). |
| Roughness | 50 % | Strength of each finer octave. |
| Bands | 3 | Marble stripes or wood rings per Size. |
| Distortion | 100 % | How much the marble stripes and wood rings are bent by the noise. |
| Contrast | 100 % | Tone contrast around mid-grey. |
| Brightness | 0 % | Shifts the tones. |
| Invert | off | Swaps dark and light. |
| Center | layer centre | Pans the texture; the wood rings centre here. |
| Evolution | 0° | Moves through the noise: the texture changes shape smoothly. |
| Evolution Speed | 0 /s | Turns of Evolution per second, for automatic animation. |
| Seed | 1 | A different texture. |
| Low Color / High Color | black / white | The colours the tones map to. |
| Composite | Replace | See below. |
| Opacity | 100 % | Blend with the original layer. |

**Composite** (both generators): *Replace* fills the layer with the generated image. *Fill
Layer Shape* fills only inside the layer's alpha, for text or shapes. *Multiply*, *Screen* and
*Overlay* blend the generated image with the layer's own pixels using the standard blend modes,
keeping its transparency.

**Added in 1.22:** Bubbles pattern, Relative Y Frequency, Rotate, Shift Speed X/Y, Point Scatter %
(0 = cells on a regular grid), Fold Above % (turns bright tones back down), Middle Color, Saturation
%, Hue Shift, Background Brightness %; Composite gains Add and Difference.

**Added in 1.23:** Bubble Profile, Octave Scale, Middle Color 2 and 3.

**Added in 1.24:** Random Cell Size % (cells and bubbles of different sizes in Cells, Cracks,
Bubbles).

### M_ColorTweak

The everyday colour adjustments in one place, applied in this order: **Channels** (reorder R,
G, B, or copy one into all three), **Hue** (turned around the grey axis, so greys stay grey),
**Saturation %**, **Brightness %**, **Gamma**, **Posterize Levels** (0 = off), **Solarize %**
(tones above `1 − Solarize` turn round towards black, the darkroom Sabattier look),
**Threshold** (black or white by brightness, with a level and a soft edge) and **Invert**.
**Mix** blends with the original. The defaults change nothing.

**Added in 1.22:** Red/Green/Blue From (incl. alpha, brightness, white, black); per-channel Scale,
Offset, Gamma; Keep Luma; Invert What (all / brightness / color); Posterize Shift, Smoothness, Keeps
Color; Solarize Brightness; Flicker Wave + Frequency.

**Added in 1.23:** Alpha From / Scale / Offset / Invert, From Gamma, Threshold Add Color and
per-color softness, posterize shift per color, flicker amount and wave phase per color.

### M_ToneMap

Replaces each colour by one picked by its brightness (a gradient map). **Tones**: Monochrome
(black → Color 2 → white), Duotone (Color 1 → 2), Tritone (1 → 2 → 3), Quadtone (1 → 4) or
Pseudo Color (a blue-to-red spectrum, like a heat map), or **Multitone**: Color 1 … Color 8 each
at its own brightness (**Color N At**), blended smoothly or in hard bands (**Band Softness**).
**Balance** pushes more of the
picture towards the dark or the light colours, **Contrast** steepens or flattens the map.

**Added in 1.22:** Invert Brightness, Threshold, Red/Green/Blue Weight, Brightness, Keep Source
Color, Pseudo Color Repeats + Hue Shift; Band Softness now also works for Duo/Tri/Quadtone (and
Monochrome).

**Added in 1.23:** softness per color step, Tritone/Quadtone middle color positions, Multitone "Use
Color 2-7", Pseudo Color Shade By Source.

### M_HalfTone

Redraws the picture as a printing screen. **Pattern**: Dots (their area follows the darkness of
the cell), Lines, or Rings around **Center**. **Ink**: One Ink (Ink Color on Paper Color), CMY
(three screens at the printers' angles, mixed subtractively), or Picture Colors (dots in the
cell's own colour). **Size** is the cell size, **Angle** turns the screen, **Softness**
anti-aliases the dots.

**Added in 1.22:** ink "RGB", Marks (Ink/Paper), Dot Width %, Lighten %, Smooth Source, Shift X/Y,
per-colour shifts, Ring Phase.

**Added in 1.23:** Ring Count (0 = all).

### M_Mosaic

**Squares** (each cell the exact average of its pixels), **Hexagons**, or a **Fly's Eye** of
squares, hexagons or circles, where each cell is a small lens showing the picture around it
(**Lens View %**: 300 % squeezes three cells' worth into one, negative turns it upside down).
**Gap** draws grout lines in **Gap Color**; **Grid Origin** moves the grid.

**Added in 1.22:** Cell Rel Height %, Grid Angle, Edge Softness %, Smooth Colors, Lens Turn, View
Distance, Wrap, Circle Size %. Not on Roman Tile: rel height / grid angle.

**Added in 1.24:** Circle Overlap for circles larger than 100 %
(Clipped/Average/Screen/Max/Min/Multiply), Tile Shape Hexagon for Roman Tile.

### M_EdgeStyle

Finds the edges of the brightness (Sobel, after a soft blur of **Width** px) and draws with
them: **Edges** (white on black), **Colored Edges** (the picture with its edges in Edge
Color), **Emboss** (grey relief lit from **Light Angle**), **Emboss Color** (the picture lit
the same way) or **Sketch** (dark lines on white). **Strength %** sets how strong the edges are.

**Added in 1.22:** style "Colorize Edges" (Top/Right/Bottom/Left Color, Turn Colors), Edge Type
(Brightness/RGB/Chroma), Threshold %, Light Color, One Way, Distort Amount %, Dispersion %, Wrap,
Seed.

**Added in 1.23:** Edge Saturation %, Red/Green/Blue Weight %.

**Added in 1.24:** Second Width (Double Edges), Offset Color (all styles but Pencil Strokes).

### M_Kaleido

A mirror kaleidoscope: **Radial** (**Segments** mirrored wedges around Center), **Triangles**
(three mirrors at 60°), **Squares**, **Diamonds** or **Octagons** (mirrored tiles of **Cell
Size**), or **Polar Wrap** (the picture wrapped into a disc: its width around each of the
**Segments**, its height outward to **Cell Size** px, like a cylindrical mirror). **Source**
picks which part of the picture is reflected; animate **Rotation** to spin it.

**Added in 1.22:** Rotate Mirrors, Inside Spin, Picture Zoom, Inside Shift X/Y, Stretch X/Y,
Kaleidoscope Amount; Edges Tile/Reflect.

### M_LensWarp

Warps around **Center**: **Bubble** (+ bulges, − pinches, inside Radius), **Vortex** (a twist
that fades out at the radius), **Fish-Eye** (barrel or pincushion over the whole frame),
**Polar** (the frame wrapped around Center, blended in by Amount), **Waves** (sideways waves
across Wave Direction), **Ripples** (rings from Center, fading out at Radius) and **Magnify**
(a loupe: Amount 100 % = 4×). Waves and Ripples move on their own at **Wave Speed** cycles per
second.

**Added in 1.22:** the same amounts, direction turn and picture transform; warp "Puff" (bright parts
swell or shrivel, Puff Smoothness); Wave Phase, Shape Height/Rotation (elliptical), Inner Radius,
Vortex Speed, Lens Edge Width, Polar Angle/Repeats/Inner/Outer Radius, Wave 2 Height/Speed; Edges
Tile/Reflect.

**Added in 1.23:** Wave Displace Angle and Wave 2 Displace Angle.

**Added in 1.24:** Inner / Outer Softness (fade widths of Ripples and Puddle; 0 = built in), Polar
Soften Outer Edge / Inner Edge / Seam %, Vertical Edges ("Same as Edges" by default).

### M_Shake

Camera shake from smooth random curves over time: **Amplitude** (px), **Rotation** (degrees),
**Zoom %**, **Frequency** (how fast it moves) and **Roughness** (faster jitter on top), each
on its own track, the same every render (**Random Seed** for another). Key **Amount %** to
start and stop it. **Scale to Hide Edges** zooms in just enough that the frame's edges never
show.

**Added in 1.22:** Style (Smooth/Twitchy/Jumpy), Time Offset, Horizontal/Vertical Amount %, separate
Position/Rotation/Zoom Frequency %, Wave (horizontal, vertical, rotation, zoom, frequency, phase),
Motion Blur + Length, Color Separation, Edges now also Mirror / Tile.

**Added in 1.23:** Horizontal/Vertical Frequency, wave frequency per axis and horizontal wave phase,
Twitchy Stillness and Burst Frequency, Drift, Center Bias, Z Distance, Red/Green/Blue amount and
time offset, Color Randomness + Frequency.

**Added in 1.24:** Wave: Rotation / Zoom Frequency %, Wave Phase (rotation) / (zoom), Vertical
Edges.

### M_Blur

**Blur** (by *Size*, stretched by *Aspect*: −100 % only across, +100 % only up and down),
**Channels** (red, green and blue each by its own size) or **Chroma Only** (only the colour is
blurred, the brightness stays sharp, the way video smears colour) or **Soft Focus** (the blur,
brightened by **Soft Brightness** and lifted by **Offset Darks**, mixed in by **Soft Amount**: a
diffusion-filter glow with the detail kept). *Edges*: transparent or the
edge pixels repeated, so a full-frame picture keeps its borders.

**Added in 1.22:** Width X %, Width Y %, Filter (Gaussian / Triangle / Box), Edges gains Reflect,
Luma Size (soften brightness in Chroma Only). Offset Darks now also works outside Soft Focus (there
it acts on the soft layer, as before).

**Added in 1.23:** Alpha Size, Scale Red/Green/Blue/Alpha % (Channels), Scale Color/Brightness %
(Chroma Only), Output Black And White.

**Added in 1.24:** Shift Red/Green/Blue X and Y (move each colour on its own, Channels style),
Offset Red/Green/Blue/Alpha % (lift or lower that channel's darks).

### M_Sharpen

**Unsharp Mask** (*Amount* of the detail lost to a blur of *Radius* is added back; *Threshold*
leaves small differences alone, so grain and flat areas aren't sharpened), **Median** (each
pixel becomes the one of middle brightness in its 3 × 3 or 5 × 5 neighbourhood: removes specks
and dust, keeps edges) or **Band Pass** (only the detail between the *Fine* and *Coarse* sizes,
as relief on grey).

**Added in 1.22:** Tiny/Small/Medium/Large Details %, Sharpen Brightness/Color/Red/Green/Blue %,
Median Size "Radius" with Median Radius + Height %, Median By (Brightness/Each Channel), Band Color,
Band Level %.

**Added in 1.24:** Median Red/Green/Blue/Alpha % (window per channel, Median By Each Channel), style
Grain Remove with Grain Smooth, Smooth Brightness/Color %, Edge Width/Scale/Threshold, Grain Show.

### M_Glint

Star glints from the highlights: every light above *Threshold* throws *Spikes* lines (at
*Angle* and evenly around), fading out over *Length* by *Falloff*. Two spikes at 90° make a
horizontal **streak**. *Tint* colours them, or *Rainbow* runs a spectrum along each spike.
Long spikes are drawn on a smaller copy and scaled up, so they stay fast.

By default a light throws eight spikes: horizontal, vertical and two shorter diagonals, white at
the core and blue at the tips.

**Added in 1.22:** Size and Brightness X / Y / Diagonal 1 / Diagonal 2, Red/Green/Blue Length,
Threshold Blur, Glint Blur.

**Added in 1.23:** Rainbow Shift Out, Red/Blue Shift, Glare Rays (count, length, brightness, seed).

### M_GlowFX

Glows with character: **Rainbow** (halos coloured by their strength, red near the light to
violet at the edge), **Rings** (a bright ring around each light, *Ring Width*), **Darks** (the
dark parts spread and darken their surroundings), **Noise** (the glow broken up by drifting
noise, *Noise Size* and *Noise Speed*), **Orthicon** (a tight glow in a dark halo) and
**Distance** (light spills only into the dark side of bright edges, red, green and blue reaching
different distances: *Color Fringe*).

**Added in 1.22:** Color Rings, Ring Phase, Ring Phase Speed, Ring Twist, Phase Red/Green/Blue
(Aura), Noise Amount, Noise Octaves, Falloff (Ultra), Halo Darkness (Orthicon), widths.

**Added in 1.23:** Edges Reflect (margin up to 1/8 of the frame), ring count and thickness per
colour, Aura Brightness, coloured Darks and dark halo (colour, width, Protect Lights), Noise
Height/Drift/Jumps, Halation spread/inside/edge band, After Glow colour and width, Vertical Streaks,
Glow From Edges, Light Texture.

**Added in 1.24:** Glow From Edges: Edge Smooth, Edge Thin %.

### M_PrismLens

The picture (or, with **Threshold**, only its bright parts) reflected, mirrored, inside facets of a
cut-glass prism:
one facet (**Single**), a line of **Copies** **Distance** apart along **Direction** (**Linear**),
or a ring (**Radial**). **Shape** Polygon (**Sides**) or Ellipse; **Size**, **Rotate**,
**Softness**; each copy **Size Fade** % smaller and **Opacity Fade** % fainter. **Chromatic
Shift** splits red and blue at the facet edges. **Reflection Center** and **Reflection Zoom** pick
what is reflected. **Combine**: laid over the layer like glass (Composite), added as light, or alone.

**Added in 1.22:** Relative Width, Start Offset, Reflect Both Directions, Ring Start/Total Angle,
Rows (+ distance), Reflection Opacity, Source Rotate, Flip H/V, Blur Source, Threshold Softness,
Source Wrap, Glow (+ width, threshold), three-point colour Gradient.

**Added in 1.23:** Row Start Offset, Row and Ring Opacity/Size Fade, Source Tilt and Swivel,
Reflection Saturation and Hue, and Combine *Composite* (the facets lie over the picture like glass;
the default).

**Added in 1.24:** Spacing Bias % (bunches copies to one end), Chromatic Steps (3 to 16 colour
steps), Floating Lights + Brightness, Size, Drift X/Y (soft lights drifting over the reflections).

### M_FilmDamage

Old film, new damage on every frame: **Scratches** (vertical lines that stay put for a few
seconds and flicker), **Dust** (specks, mostly small), **Hair** (a curved hair on *Hair Chance*
% of frames), **Flicker** and **Gate Weave**. *Damage*: dark, light or mixed. *Amount* scales it
all; *Random Seed* gives another reel.

**Added in 1.22:** Own controls per group. Dust: Size Variation, Opacity, Dark/Light Color.
Scratches: Width, Length, Roughness, Gaps, Area Center/Width, Dark/Light Color. Hairs: per Frame,
Size, Opacity, Stays (seconds), Wiggle, colors. Stains: Size, Opacity, Stays, Color. Grain: Size,
Color, In Darks, In Brights. Flicker Rate / Wave / Wave Frequency / Color; Softness Flutter + Rate
(defocus); Shake, Shake Rate, Shake Blur; Vignette Radius/Softness; Tint Darks/Lights.

**Added in 1.23:** Scratch Taper, Light Scratch Length, Stain Second Color + %, Weave Speed, Frame
Border (black bar in the gate), Vignette Height, Grain Red/Green/Blue, Grain Stays, Gamma, Glow
(Width, Threshold, Color).

**Added in 1.24:** Damage Steps (3:2 Pulldown, 18 or 12 pictures per second; holds the whole
damage), Pulldown Phase (0-4).

### M_VideoDamage

**VHS** (colour bleeding to the right, *Tracking* tears with noise, row jitter, noise, faint
scan lines), **TV** (static, a ghost, a bar rolling down at *Roll Speed*, scan lines), **Scan
Lines** (every *Line Spacing* px, *Mono* for black and white) or **JPEG** (real 8 × 8 DCT block
compression at *JPEG Quality*, with 16 or 32 px blocks for a cruder look).

**Added in 1.22:** VHS: Line Jitter, Red/Blue Shift, Soften, Sharpen, Dropout Streaks + Length,
Sparkles, Fast Forward. TV: Ghost %, Spacing, Ghosts, Sideways Hold, Vertical Roll, Bar Brightness,
Color Stripes, Switch Off. Scan Lines: Angle, Roll, Sharpness, Color Fringe. JPEG: High Frequencies,
Broken Blocks. Digital: Block Width, How Often.

**Added in 1.23:** share per digital-damage kind, Block Shift Amount, Block Noise Color, Invert
Darken, Bright Noise + Threshold, Flow Amount; Noise Size, Tint, Vignette; VHS Black Streaks and
Streak Opacity; TV Negative Ghosts; Scan Lines line/gap colors, noise, brightness, gamma; JPEG
damage for brightness/color and how long errors stay.

**Added in 1.24:** TV: Fish Eye % (bulges or pinches the TV picture; corners stay).

### M_PixelSort

Glitch-art sorting: along rows or columns (*Direction*), the runs of pixels whose brightness is
between *Lower* and *Upper* are sorted by brightness, hue or saturation into smooth streaks;
*Max Length* chops long runs.

**Added in 1.22:** Lines (Straight/Radial/Circular), Sort Angle, Center, Start Angle, Degrees, Inner
Radius %, Range (Inside/Outside), Restarts, Seed, Soften Ends; Sort By adds Red, Green, Blue,
Average, Minimum, Maximum.

**Added in 1.23:** Vary Start % (Radial and Circular).

**Added in 1.24:** Ray Thickness (Radial and Circular), Ray Length % (Radial).

### M_PaintStyle

**Oil** (the Kuwahara filter: smooth strokes, sharp edges; **Radius**), **Cartoon** (smoothed
colours cut into **Levels** flat bands with dark outlines, **Edge Threshold**), **Crosshatch**
(pen hatching that thickens with darkness) or **Etching** (engraved lines across **Line Angle**
that swell with darkness). Lines are in **Ink Color** on **Paper Color**.

**Added in 1.22:** New styles: Pointillize, Painted Cartoon. New: Sharpen %, Seed, Jitter Frames,
Outline Strength %, Band Phase/Softness %, three Hatch levels, Line Weight %, Line Shift, Etch Wave
%/Length, Source Color %, Source Paper %, Ink Outlines %, Tint Darks/Lights.

**Added in 1.24:** Etch Warp and Etch Warp Smooth, Dab Shape (Round/Square/Diamond/Dash), Dab Angle,
Dab Vary Angle %, Dab Vary Size %.

### M_Scramble

**Diffuse** (each pixel from a random one within **Amount** px: frosted glass), **Tile
Scramble** (**Shuffle %** of the **Size** px tiles swapped around) or **Strip Slide** (alternate
strips slid opposite ways). **Shuffle Speed** reshuffles over time.

**Added in 1.22:** Diffuse Horizontal/Vertical %; Tiles Width % and grid move; Strips Angle, Uneven
Widths, Order, Progress, Motion Blur; Edges (repeat, transparent, tile, mirror).

**Added in 1.23:** tile swap distance across/down, tile Z Distance, strip Shift, strip Slow Start.

**Added in 1.24:** Tiles: Rotate Swap Direction (turns where each swapped tile is taken from).

### M_VintageColor

Film colour processes: **Two-Strip** (no green/blue separation: warm skin, teal skies),
**Three-Strip** (rich, separated dye-transfer colour), **Bleach Bypass**, **Cross Process**,
**Dog Vision** (red-green colour blindness) and **Sepia**, blended in by **Amount**.

**Added in 1.22:** Two-Strip Red/Cyan Dye, Three-Strip Key Layer, Dog Vision color pair + Turn Hues,
Tint, Grain.

**Added in 1.23:** Two-Strip camera filters, Dog Vision red/green/blue input and a blur per color,
Soft Focus, Sharpen, Grain Size.

### M_Textures

Thirteen animated textures: Plasma, Moire, Loops, Spots, Tiles, Weave, Chroma Spiral, Micro,
Neurons, Folded, Flux, Noise Emboss and Noise Paint, sized by **Size**, detailed by
**Complexity**, coloured from **Low** to **High Color** (or **Colorful**), with the generator
composite modes.

**Added in 1.22:** Relative Y Frequency, Rotate, Shift Speed X/Y, Phase and Phase Speed (cycles
tones through the pattern), Color Split %, Warp %, Thickness %, Softness %, Bands %
(rings/arms/stripes/paint levels/fold strength), Emboss Light Angle, Invert, Middle Color,
Brightness %, Offset Darks %, Saturation %, Hue Shift, Glow % and Glow Width, Background Brightness
%; Composite gains Add and Difference.

**Added in 1.23:** Middle Color 2 and 3, Moire Ring Offset X / Y.

**Added in 1.24:** Edge Softness Red / Green / Blue % (edge softness per colour in Spots, Tiles,
Neurons), Glow Width Red / Green / Blue % (glow spread per colour, every texture), Weave Horizontal
/ Vertical Octaves (finer fibres along each thread direction).

### M_CloudsFX

Fractal clouds as **Multi Color** (four colours), **Perspective** (a cloudy sky receding to a
**Horizon**), **Psyko** (warped rainbow swirls) or **Vortex** (a spiral storm, **Twist**),
evolving and drifting over time.

**Added in 1.22:** Relative Y Frequency, Rotate (rolls the sky), Drift Y, Phase and Phase Speed,
Color Noise %, Rainbow Band Frequency % and Rainbow Red/Green/Blue Frequency % (Psyko), Vortex Spin
Speed, Vortex Inner Radius %, Perspective Distance %, Brightness %, Offset Darks %, Saturation %,
Hue Shift, Background Brightness %; Composite gains Add and Difference.

**Added in 1.23:** Color 5 (switch), Perspective Swing, Perspective Lens Width %.

**Added in 1.24:** Boil Amount % (churning fine billows added to the clouds), Boil Speed (how fast
they churn, apart from Evolution Speed).

### M_Aurora

Northern lights: **Curtains** of fine vertical rays hanging from a waving edge at **Position**,
green low down fading to violet over **Height**, drifting at **Speed**. Put it on a night sky.

**Added in 1.22:** Start Point, End Point, Swirl (amount, size, speed), Edge Softness, Color Shift,
Light Position/Brightness/Radius.

**Added in 1.23:** two Bend Points, Swirl Complexity/Height/Size Down/Drift, Light Color, Light
Softness, Ambient Light.

### M_Defocus

A lens defocus: points spread into round or bladed (**Blades**, **Rotation**) bokeh discs of
**Radius**, highlights above **Threshold** boosted into bright discs (**Highlight Boost**),
red and blue split by **Prism**, everywhere or as **Tilt-Shift** (sharp band at **Focus
Height**). Animate Radius for a rack focus.

**Added in 1.22:** Rim Weight %, Blade Notch %, Lens Noise % + Noise Frequency/Seed, Fringe Colors
(Red/Blue, Green/Magenta), Chroma Distort %, Light Gamma, Soften, Cat's Eye %, Edges
(Repeat/Transparent/Reflect).

**Added in 1.23:** Output Black And White.

**Added in 1.24:** Defocus Tint (colours the defocused picture).

### M_EdgeBlur

**Edge-Aware Blur** (the guided filter: flat areas and skin smoothed, edges kept; **Edge
Keeping** sets what counts as an edge), **Edge Blur** (only the edges softened) or **Deband**
(smooth banded gradients and dither them).

**Added in 1.22:** style "Skin Smooth" (Skin Color, Skin Range %, Keep Texture %), Width X/Y %, Edge
Threshold / Strength / Width (Edge Blur), Smooth Luma / Chroma %, Show: Matte.

**Added in 1.23:** Use Alpha Edges (Edge Blur), Reduce Shine / Shine Threshold, Soften Shadows /
Shadow Threshold (Skin Smooth).

**Added in 1.24:** Grow Edges (widens or shrinks the matte of Edge Blur and Skin Smooth), Soften
Matte, Skin Tint.

### M_WarpTools

**Corner Pin** (four points), **Perspective** (**Tilt X / Y** through a **Lens**),
**Transform** (**Position**, **Scale**, **Rotation**), **Repeat** (transform with tiling or
mirroring), **Stretch Edges** (fill a wider frame, centre undistorted) and **Infinite Zoom**
(the picture inside itself, forever; **Zoom Ratio**, **Zoom Speed**).

**Added in 1.22:** Wrap (No/Tile/Reflect), Picture Zoom/Rotate/Shift for every warp, Scale X/Y and
Shear X/Y, Corner Pin Bulge, Perspective Roll, Zoom Center and Twist (Infinite Zoom), Strip Angle
and Depth, warp "Echo Repeat" (stepped copies with exposure bias).

**Added in 1.23:** Swivel and Tilt (Transform), Spiral Strands and Zoom % (Infinite Zoom), Stretch
Smooth, Echo Center, Echo Amount.

**Added in 1.24:** Strip Count (0 = by Strip Size), Strip Size Vary %, Strip Slow Fade % (slow
strips fade), Stretch Border Width % (leaves out the source's side borders), Stretch Shift % (moves
the evenly scaled middle), Vertical Wrap.

### M_Zebra

Monitor checks: **Zebra** stripes over areas brighter than **Level** (or in a **Color**),
**Hotspots**, **Bad Colors** (out of the legal range) and **Clamp Chroma** (legalise
over-saturated colour to **Max Chroma**).

**Added in 1.22:** New styles: Contour Stripes, Color Contour Stripes (Frequency, per-colour
frequency, Phase, Phase Speed, Brightness, Offset, Scale By Source). New: Source Blur, Min/Max
Channel %, Min/Max Luma %, Low Color, Scale Chroma/Luma %, Mix With Source %. Bad Colors now paints
below-limit pixels (negative values by default) in Low Color (blue).

**Added in 1.23:** Red/Green/Blue Phase (Color Contour Stripes).

**Added in 1.24:** Output Matte, Stripe Saturation % (contour styles).

### M_Lighting

**Spot Light** (a soft-rimmed pool of light from **Light Position** aimed at **Target**, the
rest at **Ambient**) or **Light 3D** (the picture's brightness as a relief, lit from **Azimuth**
and **Elevation** with diffuse light and a specular **Shine**).

**Added in 1.22:** Second Light (spot position/target or 3D direction, colour, intensity), Ambient
Color, Spot Falloff, Combine (Multiply / Lights Only / Add / Screen / Overlay).

**Added in 1.23:** All Lights brightness/colour/shift and target shift, Diffuse, highlight per
light, third and fourth light (Light 3D).

### M_BokehLights

**Bokeh** (drifting out-of-focus light discs, round or bladed, rim-bright, between two colours)
or **Flashbulbs** (camera flashes popping at **Rate** per second).

**Added in 1.22:** Vary Size/Hue/Saturation/Brightness, Relative Height, Edge Softness, Rim
Brightness, Blade Roundness, Rotate Shape, Color Fringe, Lens Noise (+ frequency), Flicker (+ speed,
randomness), Wander (+ speed), Size Drift (+ speed), Shift Speed X/Y, Use Source Color (+
smoothing), Flash Color, Flash Decay Speed, Flash Hold Frames.

**Added in 1.23:** Shift Start X/Y, Noise Width, Wander Roughness, Flash Gamma, Flash Timing
Randomness.

### M_Caustics

The moving net of light on the bottom of a pool: two layers of wandering cells, brightest where
their walls cross. **Size**, **Speed**, **Sharpness**, **Color**.

**Added in 1.22:** Shift, Dark Color (fills the dim areas), Complexity, Wobble.

**Added in 1.23:** Dark Offset, Ray Blur.

### M_Dust

**Dust** (motes floating in the air with depth, wind and glints) or **Static** (new video static
on every frame, mono or colour).

**Added in 1.22:** Vary Hue/Saturation/Brightness, Softness, Vary Drift Speed/Angle, Depth Drift,
Near Fade, Turbulence Scale/Speed/X/Y/Octaves, Flicker (+ speed, randomness), Glint, Depth
Blur/Focus Depth/Depth Of Field, Combine modes; Static: Mono Noise, Color Noise, Noise Color.

**Added in 1.23:** Vary Turbulence, Flicker Octaves.

**Added in 1.24:** Perspective % (near motes sit farther from the middle; with Depth Drift they
stream past the camera).

### M_MuzzleFlash

A muzzle flash at **Position** firing along **Angle**: hot core, main flame and **Prongs** side
flames with glow, a new shape every shot (**Flash Every** frames).

**Added in 1.22:** Elevation, Shift Out, Core Color, main/side Length, Width, Brightness, Puff
(ragged flame), Side Angle, Puff Detail, Glow Color/Amount/Width, Flash Length and Fade, Start Time,
Stop After.

**Added in 1.23:** Blur, Mid Color (+ amount, density), Flash Shape "Always The Same".

### M_Shape

Rectangle (rounded), ellipse, polygon, star or ring with fill, stroke and feather, over the layer,
alone, or cutting out the layer.

**Added in 1.22:** Swirl, Round Toward Circle %, Background Color and Opacity; Composite gains
Multiply, Add, Screen, Difference, Overlay. Sides / Points now goes up to 500.

**Added in 1.23:** Rotate Before Stretch.

**Added in 1.24:** Background Brightness % (the layer under the shape).

### M_Grunge

Stains, speckles, scratches and dirty edges in a **Dirt Color**, still or new every frame.

**Added in 1.22:** Speckle Size, Scratch Opacity, Hairs, Second Color + %, Blur Dirt, Emboss, Blink
+ Speed, Shake + Rate, Combine (Multiply, Screen, Add, Overlay, Normal, Dirt Only).

**Added in 1.23:** 11 more Combine modes, Emboss Light Angle, Background Brightness, Edge Width,
Invert Edges, Stain Opacity, Shake Across/Down, Blink Together.

**Added in 1.24:** Edge Frame Height %, Edge Frame Shift X / Y (shape and place of the frame the
edge dirt follows), Blur Dirt Across % / Down %.

### M_LaserBeam

A bolt on the path from **Start** to **Stop**, **Length** % of it long, centred at **Position** %
(animate −50 → 150 % to fire it across). A **Core Color** line inside an **Edge Color** glow
(**Width**, **Glow** ×, **Color Balance**), tapered by **Shape** (Smooth, Spear, Forward,
Backward) and dimmed by **Fade Front** / **Fade Back**. **Breakup** pulses it, **Atmosphere**
adds dusty haze. Screen, Add or the beam alone.

**Added in 1.22:** Shift, Core Softness, Perspective, Travel Speed.

**Added in 1.23:** Fire At + Flight Seconds (one timed shot), atmosphere frequency, detail, speed,
seed.

### M_PointGradient

Up to six coloured points (**Point N On**, **Color N**, **Point N**, **Size N**) blended smoothly
by distance; **Softness** 100 % gives wide blends, 0 % nearly flat regions. Dithered; laid over
the layer with **Composite** and **Opacity**.

**Added in 1.22:** Softness % per point (1-6), Brightness %, Saturation %, Background Brightness %;
Composite gains Add and Difference.

### M_Luna

A moon at **Center**, **Size** (radius) and **Rotation**, lit at **Lunar Phase** (0° new, 90°
first quarter, 180° full, 270° last quarter). It reflects light like the real moon (a full moon
is evenly bright to its edge). Seas and craters come from noise (**Bumpiness**, **Contrast**);
**Earth Glow** lights the dark side faintly. **Glow** and a wide **Halo** (**Halo Tint**)
surround it, **Atmosphere** passes haze in front. **Combine**: over the layer (**Background** %
dims it), Add, Screen, or the moon alone.

**Added in 1.22:** Phase From Date (year, month, day, hour), Surface Gamma, Edge Softness, Sky
Color, Halo Color Fringe, Atmosphere Turbulence, Combine: Lighten and Clear Shadow.

**Added in 1.23:** Minute, GMT Offset, Earth Glow Color, Halo As Ring (inner/outer softness), Halo
Saturation, Affect Alpha.

### M_MatteOps

Refines the matte (**Matte From** alpha or luminance, **Invert Matte**): **Shrink / Grow** moves
the edge in or out by that many pixels, **Edge Softness** widens it, **Edge Noise** roughens it
(**Noise Size**, **Noise Speed**), **Post Blur** blurs it. A grown edge takes the colours of the
nearest solid pixels. **Output**: the layer with the new matte, or the matte alone.

**Added in 1.22:** Output "Matte as Alpha".

**Added in 1.23:** Noise Octaves, Width Across, Shift, Noise Stays, Post Blur Shape (Gaussian /
Triangle / Box).

**Added in 1.24:** Output "Layer, Color Unmultiplied" (colour at full strength under the new matte).

### M_Lightning

An electric bolt from **Start** to **End**: jagged at every scale (**Detail**, **Wiggle** %),
with **Branches** forking off (**Branch Length** %), a bright **Core** and a **Glow** out to
**Glow Radius**. It crackles into a new shape **Speed** times a second (0 holds one shape).
**Wiggle** 0 gives a straight beam.

**Added in 1.22:** Curve, Length, Start Offset, Taper Start/End, Branch Angle, Branch Width, Smooth
Motion, Glow Color Gradient with Glow End Color, Glow Width Red/Green/Blue.

**Added in 1.23:** two Bend Points, Core Brightness/Blur, Branch Tint, Branches Only, Secondary
Bolts (count, width, length, tint), Vary Width, Bolt Noise, Loop Speed, Glow Spread, After Glow.

**Added in 1.24:** Vary Bolt Hue %, Vary Branch Hue %, Swivel, Tilt (bolts turned in space, in
perspective).

### M_Sparkles

**Count** twinkling stars scattered everywhere or only on the bright areas (**Emit From**,
**Threshold**): each its own size, spikes, twinkle rate and phase, so they flash at different
moments. **Color**, or **Color Variety** for mixed hues.

**Added in 1.22:** Spike Layout (Axis Star = eight-point star with brightness and size per
direction), Rotate Spikes, Size Red/Green/Blue, Move Speed X/Y. Direction controls only act in Axis
Star. Default stays the randomly turned spikes, without coloured fringes.

**Added in 1.23:** Shift Start X/Y, Swap Diagonals.

### M_Grid

Lines, dots, lines and dots, or a checkerboard, **Spacing X / Y** apart, turned by **Angle**
about **Origin**, anti-aliased, over the layer or alone.

**Added in 1.22:** Horizontal/Vertical Line Width %, Major Line Every and Major Line Width %, Tilt,
Swing and Perspective Distance %; Output gains Exclusion.

**Added in 1.23:** Boxes Across / Boxes Down (0 = use Spacing).

**Added in 1.24:** Background Brightness % (dims or lifts the layer under the grid).

### M_LightLeak

Soft blooms of coloured light (**Color 1/2/3**) drifting in from the frame edges at **Drift
Speed**, breathing with **Flicker**, screened or added over the picture.

**Added in 1.22:** Leak Color, Leak Gamma, Scale Lights, Offset Darks, Blob Coloring (Edge to
Center, with Color Midpoint), Softness, Blob Height, Blob Angle, Noise Amount/Frequency/Detail/Boil,
Flicker Speed, Random Motion (+ speed), Shift, Glow (+ width, threshold).

**Added in 1.23:** Color 1/2/3 Blob Size, Brightness and Speed (brightness 0 switches that group
off), Noise Height.

**Added in 1.24:** Color 1/2/3 Blob Angle and Blob Shift (turn and move each colour group on its
own).

### M_DropShadow

A soft shadow of the layer's shape: **Color**, **Opacity**, **Direction**, **Distance**,
**Softness** and **Spread**, under the layer or alone (**Shadow Only**).

**Added in 1.22:** Layer Opacity % (fade the layer while its shadow stays).

### Transitions

All four share **Transition Completion** (0–100 %, 0 by default). The ends are exact: at 0 %
the layer is passed through unchanged, and at 100 % it's fully transparent, whatever the
other settings.

### M_Dissolve

Dissolves (Transition Completion 0 % untouched, 100 % gone): **Crossfade**, **Blur**,
**Luma** (darks or lights first), **Speckle** (pixels go in random clumps), **Static**,
**Pixelate** (blocks grow), **Waves**, **Vortex**, **Puddle**, **Distort** and **Shake**: the
picture is disturbed more and more (**Amount**) while it fades out over the second part. Also
**Bubble**, **Pixel Sort**, **Digital Damage**, **Pixel Mosh**, **Paint** and **Diffuse**
(every pixel scattered up to Amount px, breaking the picture into sand).

**Wrap** picks what moved pixels show past the frame: nothing, the picture again (Tile), mirrored
(Reflect) or its edge pixels repeated.

**Added in 1.22:** All styles: Direction (off / on), Slow In %, Slow Out %, Fade Speed. Per style:
Wrap, Height %, Frequency, Angle, Motion Speed, Film Gamma, Luma Smoothing, Damage Color Glitches %,
Sort Shape (lines / rays / circles), Sort By, Sort Order, Shake Motion Blur %, Shake RGB Split %,
Pixelate Wipe Width %. Vortex now follows Amount.

**Added in 1.23:** Blur Filter (Gauss/Triangle/Box), Wave Displace Angle, Vortex Rotate, Puddle
Inner/Outer Radius, Shake Zoom and Tilt, Sort By red/green/blue/darkest/brightest channel, Sort Max
Length, Sort Inner Radius, Sort Degrees.

**Added in 1.24:** Damage Shift Amount, Damage Invert / Pixelate / Color Split / Noise Flare
switches, Damage Flow % (blocks drawn out sideways).

### M_WipeShapes

Patterned wipes: **Wedge**, **Double Wedge**, **Four Wedges**, **Rings**, **Dots**, **Cells**,
**Blobs**, **Plasma**, **Moire**, **Weave** and **Stripes**, around **Center**, turned by
**Angle**, **Size** apart, with **Softness** and an optional coloured **Edge**.

**Added in 1.22:** Transition, Order (reversed), Width %, Gradient % and Angle, Pattern Speed,
Grunge % and Size, edge Opacity / Shift / Glow / Glow Width / Glow Color. Angle now also turns the
grid and field patterns.

**Added in 1.23:** Edge Hardness, glow width per colour, Glow Noise and speed, Pattern Shift X/Y,
Noise Detail, Ring Bulge, Radial Gradient, Moire Spread.

**Added in 1.24:** Moire A/B Frequency, Width, Rotate (rotate shows when Width is not 100); Weave
Speed Across / Down.

### M_SwishPan

A whip pan: the layer slides off along **Direction** (**Distance** % of the frame) with motion
blur that follows its speed (**Blur** %). **Easing**: Whip (slow, fast, slow), Accelerate or
Linear.

**Added in 1.22:** Transition (off / on), Slow In/Out %, Edges (No / Tile / Reflect), Center, Blur
Angle, Brightness %.

**Added in 1.23:** Red/Green/Blue Blur, Offset Darks.

**Added in 1.24:** Blur Bias % (streak behind or ahead of the moving picture).

### M_LightDissolve

The layer fades out through a burst of light peaking half way (**Intensity**, **Size**,
**Center**, **Tint**): **Glow**, **Glare**, **Glint**, **Rainbow Glint**, **Rays**, **Edge
Rays**, **Lens Flare**, **Light Leak**, **Flashbulbs**, **Zap** or **Film Burn** (holes burning
open with glowing edges).

**Added in 1.22:** Transition Direction, Dissolve Speed, Light Threshold, Threshold Add Color, Light
From Alpha, Light Saturation/Hue/Gamma, Soften Light, Combine (Add/Screen), Source Opacity, Affect
Alpha, Center Travel + angle, Shrink; Glow: width X/Y/R/G/B; Glint/Glare: Spike Count and Rotation;
Rays: length per colour, Shimmer (+ frequency); Zap: Max Bolts, Branching, Bolt and Glow Color;
Flashbulbs: Max Flashes, Hold Frames, Flash Height, Vary Brightness; Light Leak: size change; Film
Burn: Burn Color and Edge Width.

**Added in 1.23:** Slow In/Out, Combine "Darken" (dark rays), Glow Falloff, Reverse Rays, Rays Fade,
Flash Gamma, Vary Flash Size, Flash Afterglow, Bolt Ends with Start/End points and Vary End Point,
Bolt Width, Bolt Glow Width, Leak Flicker (+ speed), Flare Hotspot/Rays/Rings/Ring Size.

**Added in 1.24:** Glow style: After Glow %, After Glow Width %, After Glow Color, After Glow
Stretch X/Y % (a second, wider glow under the first).

### M_MotionTransition

**Card Flip** (turns in perspective until edge-on), **Film Roll** (slips out of the gate),
**TV Channel Change** (squeezes to a line, then a dot), **Strip Slide**, **Parallax Strips**,
**Hyper Push** (shoots away), **Hyper Pull** (rushes past), **Flutter Cut** (flickers out) and
**Swish 3D** (swings away in perspective, swivelling, tilting and receding, motion-blurred).

**Added in 1.22:** All styles: Direction, Slow In %, Slow Out %, Amount %. Wrap (No / Tile /
Reflect) for Parallax Strips, Hyper Push/Pull, Swish 3D. Per style: strip angle, slide order, slide
ways, strip size variation, parallax speed variation, card flip turns / direction / slide / shading,
perspective, film frames rolled and frame line, zoom center, spin, colour fringe, bright boost,
camera shake, swing swivel / tilt / shift / depth, flutter rate and flash, TV static / roll / tear /
ghost.

**Added in 1.23:** Brightness, Mid Brightness, Swing Scale/Shear, Zoom Lens Distortion, Camera Shake
Rate, Boost Threshold, Darken Darks, card drop shadow, film glow/flicker/shake, Strip Stagger/Shift,
TV Bars/Color Stripes/Jitter.

**Added in 1.24:** Style "Floating Strips" (rectangles of the picture float off at their own
depths), Floating Strips: Count and Depth.

### M_ShapeReveal

| Parameter | Default | |
|---|---|---|
| Shape | Linear | Linear (a straight edge), Clock (a hand sweeping round the Center), Circle, Diamond, Rectangle or Star (an iris opening from the Center), Blinds (parallel slats that all wipe at once) or Checkerboard (half the squares go first, then the rest). |
| Direction | 90° | Which way the edge travels (0° is up, 90° is right); where the clock hand starts; the angle of the diamond, star, blinds and checkerboard. |
| Center | layer centre | Centre of the clock and the irises. |
| Feather | 0 px | Softness of the edge, the same in pixels for every shape. |
| Count | 8 | Blinds slats or checkerboard squares across the frame; points of the star. |
| Reverse | off | Runs the wipe the other way: the iris closes in towards the Center, the clock turns anticlockwise. |
| Edge Width | 0 px | Draws a line of Edge Color along the cut. |
| Edge Color | red | The line's colour (its alpha is the line's opacity). |

**Added in 1.22:** Transition, Width %, Star Inner %, Gradient % and Angle, Grunge / Size / Speed,
edge line Opacity / Softness / Shift, Edge Glow %, Glow Width, Glow Color.

**Added in 1.23:** glow width per colour, Glow Noise and speed, Rectangle Angle, Checker Style (Grow
Squares).

**Added in 1.24:** Clock Wedge Opening % (a second hand opens the other way), Diffuse Picture
(scatters the picture near the edge).

### M_NoiseReveal

| Parameter | Default | |
|---|---|---|
| Edge Style | None | None (a clean dissolve), Glow (light of Edge Color along the edge) or Burn (the layer chars before it goes, with a thin ember line). |
| Size | 150 px | Size of the noise patches. |
| Detail | 4 | Octaves of finer detail on the edge. |
| Roughness | 55 % | Strength of each finer octave: higher is more ragged. |
| Softness | 4 % | Softness of the dissolve edge. |
| Direction | Linear | None dissolves everywhere at once; Linear sweeps across the frame; Radial spreads out from the Center. |
| Direction Strength | 50 % | How much the sweep beats the noise: 0 is a pure dissolve, 100 % a clean wipe. |
| Direction Angle | 90° | For Linear: 0° goes upwards, 90° to the right. |
| Center | layer centre | For Radial. |
| Edge Width | 6 % | Width of the glowing or burning band. |
| Edge Color | orange | Colour of the glow and embers. |
| Edge Intensity | 2 | Brightness of the edge light. |
| Evolution | 0° | Moves through the noise. |
| Evolution Speed | 0 /s | Turns of Evolution per second, so the patches churn while they dissolve. |
| Seed | 1 | A different pattern. |

The noise is mapped through its own distribution, so with Direction set to None the layer
loses the same share of its area for every percent of progress.

**Added in 1.22:** Transition (off / on), Width %, Drift X/Y (moving clouds), Edge Shift, Edge Style
"Line" (solid border).

**Added in 1.23:** Shift X / Y (where the clouds start).

### M_TileScatter

| Parameter | Default | |
|---|---|---|
| Tile Motion | Shrink | Shrink (to nothing), Fade, Fall (accelerating off the bottom of the frame), Flip (turning edge-on like a card, on an axis across the Direction, darkening as it turns) or Scatter (flying away from the Center). |
| Columns | 12 | Tiles across. Rows are chosen to keep the tiles square. |
| Order | Direction | Which tiles go first: along the Direction, at Random, From Center outwards or To Center inwards. |
| Direction | 90° | For the Direction order and Flip. |
| Center | layer centre | For the From/To Center orders and Scatter. |
| Randomness | 30 % | Shuffles the order. |
| Tile Duration | 40 % | How much of the transition each tile takes. 100 % moves them all together. |
| Rotation | 90° | How far tiles turn as they shrink, fall or scatter (each one by a random 0.5–1.5 × this, either way). |
| Seed | 1 | A different shuffle. |

**Added in 1.22:** Transition (Tiles Leave / Tiles Arrive), Tile Height %, Slow In / Out %.

**Added in 1.23:** Tile Motion "Scramble"; Tile Shape hexagons/triangles/diamonds/stars that open as
growing holes (Shape Angle, Softness, Border Width and Color).

**Added in 1.24:** Shape Glow %, Shape Glow Width, Shape Glow Color (hexagon/triangle/diamond/star
shapes only, like the border).

### M_BlowoutFade

| Parameter | Default | |
|---|---|---|
| Style | Flash | Flash (over-exposes into light), Defocus (blurs out of focus) or Flash + Defocus. |
| Peak Exposure | 3 stops | How much brighter the layer gets at the peak. Each stop doubles the light. |
| Peak At | 70 % | When the flash reaches full strength. It eases in, then stays at full until the end. |
| Glow Radius | 120 px | How far the over-exposed light spills (grows with the flash). |
| Glow Amount | 100 % | Strength of the spill. |
| Wash Out | 50 % | How far the layer turns into a sheet of Flash Color at the peak. |
| Flash Color | warm white | The colour it washes out to. |
| Blur Radius | 40 px | Defocus: the blur at 100 %. It grows over the whole transition. |
| Fade Start | 50 % | When the layer starts fading. It's fully transparent at 100 %. |

**Added in 1.22:** Transition Direction (Fade Out/In), Bloom Threshold/Color/Width X/Y/R/G/B, Blur
Height, Highlight Threshold, Defocus Brightness.

**Added in 1.23:** Lens Noise, Noise Frequency (on the out-of-focus part).

**Added in 1.24:** Iris Roundness %, Iris Rim Brightness %, Noise Seed.

### Time effects

These read the layer's other frames (see *Using the effects* above: footage, a precomp, or an
adjustment layer with the clip picked). M_FlowMotionBlur and M_FlowRetime estimate **optical flow**, where every
pixel moves from one frame to the next: dense coarse-to-fine Lucas–Kanade on a [1, 3, 3, 1]
pyramid, with a 3 × 3 vector median per level (the maths is in `majestic-core/src/flow.rs`).
Vectors come from the pictures alone, so they are estimates: moderate motion looks clean, while
fast objects crossing busy backgrounds, flashes and thin details can smear or ghost at their
edges, as with any vector-based tool.

### M_FlowMotionBlur

Blurs every pixel along its own path, as a camera shutter would have: still parts stay sharp,
fast parts blur more. It runs in the helper, which asks EffectCraft for the previous and next
frames. The blur follows the motion to the next frame after the frame's centre and the motion
from the previous frame before it, so curved paths bend.

**Heavy footage.** Most of the cost of a frame is EffectCraft rendering the two neighbouring
frames for it (at 4K each takes about as long as the frame itself), then the tracking and the
blur. For a smooth preview set the viewer to Half resolution. For 4K, or when previews still lag,
set *Motion Paths* to *Straight*: it reads one neighbour instead of two. Above 1080p the
vectors are tracked at about 1080p-class density and the blur samples are spaced to match, so
a 4K frame costs about what a 1080p one did for the tracking and blur.

| Parameter | Default | |
|---|---|---|
| Shutter Angle | 180° | How long the shutter is open, in degrees of a frame. 180° is the film look, 360° blurs over the whole frame interval, up to 1440° exaggerates. |
| Max Samples | 32 | Samples per pixel at most (about one per pixel of streak up to 1080p; on larger frames one per as many pixels as keeps the same look, two at 4K). |
| Vector Detail | Half | Full, Half or Quarter resolution vectors, of the frame being rendered, and at most about 1080p, 960 × 540 or 480 × 270 pixels of vectors: a 4K frame's vectors cost what a 1080p frame's do. Half is 4× cheaper than Full and usually looks the same. A Half-resolution preview works them out at half of its halved frame, so previews are quicker. |
| Vector Smoothness | 3 | The window each vector is fitted over: larger is steadier and softer. |
| Motion Limit | 500 px | The longest vector kept per frame (tames wild vectors on flashes and cuts). |
| Edges | Repeat Edge Pixels | What the blur reads past the frame. |
| View | Motion Blur | *Motion Vectors* shows the vectors as colours: hue = direction (red right, yellow-green down, cyan left, violet up), saturation = speed, white = still. |
| Motion Source | None | The layer the motion is tracked on. *None* uses this layer. On an **adjustment layer**, pick the clip below. On an ordinary layer, another layer can supply the motion (say a clean version of the shot). |
| Motion Paths | Curved | *Curved* reads the previous and the next frame, so curved and accelerating paths bend. *Straight* reads only the next frame and mirrors its motion behind the frame: about a third quicker per frame, and the same look wherever motion is steady within a frame. |

**Added in 1.22:** Shutter Offset %, Mix With Source %.

**Added in 1.23:** Scale Lights %, Offset Darks %, Result Saturation %.

**Added in 1.24:** Edges options Tile and Reflect (streaks up to half a frame), Output Black And
White.

**Scene cuts:** the frames next to a cut blur along their own shot only; the other shot is never smeared in.

### M_FlowRetime

Plays the layer slower, faster or backwards and makes the missing in-between frames. **Native
helper only** (see *Install*).

| Parameter | Default | |
|---|---|---|
| Time Mode | Speed | *Speed* plays at Speed % from the start of the layer's source; *Source Frame* shows the frame number you set (keyframe it for full control). |
| Speed % | 50 | Playback speed, keyframeable for ramps (−1000 to 1000 %; negative plays backwards). The source time is the integral of the speed, so a ramp is exact at every frame. |
| Source Frame | 0 | The source frame to show in Source Frame mode, with fractions in between. |
| Input Frame Rate | 0 | The source's frame rate; 0 uses the composition's. |
| Frame Interpolation | Motion Flow | *Nearest Frame* repeats frames, *Frame Blend* cross-fades them, *Motion Flow* moves the pixels part of the way along the optical flow (both ways, with an occlusion check, after Super SloMo, CVPR 2018). |
| Vector Detail, Vector Smoothness, Motion Limit | Half, 3, 500 px | As in M_FlowMotionBlur. |
| Shutter Angle | 0° | Motion blur along the motion at the new speed. |
| Max Samples | 16 | For the motion blur. |
| Source Layer | None | The layer to retime. *None* retimes this layer. On an **adjustment layer**, pick the clip: its frames are shown retimed in place of the picture below. Speed counts from the start of the effect's own layer. |

The position is clamped to the source's frames, so a slow clip holds its last frame at the end
(extend the layer's out point to see all of a slowed-down clip).

**Speed.** A frame costs about the same at any point of the clip: the speed is read once per
8 frames where it is steady, and frame by frame only where it changes. Pyramids and vectors are
kept between frames (looked up by a hash of the source pixels, so an edited source is never
mixed up with an old one), so at 50 % every second output frame reuses the pair of source
frames the one before it tracked, and at 25 % three in four do. For a smooth preview, set the
viewer to Half resolution.

**Added in 1.22:** Time Modes "Stretch to Duration" (Duration %) and "Fit to Length"; Start Frame.

**Added in 1.23:** Emphasize Edges (0 = as before).

**Added in 1.24:** View "Motion Vectors" (measured motion drawn as lines), Vector View Scale %.

**Scene cuts:** between two shots the nearer frame is shown whole instead of a morph of both.

### M_TimeTools

**Native helper only** (it reads other frames). On footage or a precomp:

* **Trails**: *Echoes* earlier frames, *Echo Step* frames apart, each *Decay* % weaker, added,
  kept at their maximum, put behind the current frame, or blended (a motion smear).
* **RGB Time Offset**: red, green and blue each from its own frame (*Red / Green / Blue
  Offset*): moving things split into colours.
* **Freeze Frame**: the frame at *Freeze At* (seconds of layer time), held.
* **Reverse**: the layer played backwards.
* **Time Average**: the mean of *Frames* frames around this one: moving things blur or vanish.
* **Time Displace**: each pixel from a frame up to *Max Frames* back, chosen by its brightness
  or its height or position across (a slit-scan time slice).

**Added in 1.22:** Trails echo colour and hue shift, new frame colour/opacity, Scatter, X/Y %,
Brightness, blends Screen/In Front/Minimum; Freeze "Hold Frames" (stepped frame rate); Time Displace
Black/White Shift, from first frame, interpolation, "Slices" (direction, count, offset); Mosh Vary
Interval and Block Height.

**Added in 1.24:** Split Opacity (all frames / current frame / opaque), Split Clamp Color % (colour
no stronger than the opacity).

### M_Deflicker

**Native helper only.** **Remove** brings each frame's brightness to the average of the frames
around it (**Frames** each side): time-lapse and fluorescent flicker go, slow changes stay.
**Match** brings every frame to the brightness of the one at **Match To**. **Match Layer** copies
the flicker of a **Match Layer** (unchanged where its brightness is **Match Level**). **Per
Channel** fixes colour flicker too. **Measure Matte** (a layer's alpha or luminance, **Invert
Matte**) limits where brightness is measured: the flickering wall, not the actor in front.

**Added in 1.22:** Mode "Hold Level" (with Hold Color when Per Channel); Area Top Left / Bottom
Right = where brightness is measured.

**Scene cuts:** *Remove* only compares with frames of the same shot.

### M_Feedback

**Native helper only.** Video feedback: earlier frames come back again and again, each
**Zoom** % bigger or smaller, turned by **Rotation**, hue-turned by **Hue Shift** and fainter
by **Decay**: a tunnel into the picture, behind, added to or screened over the frame.

**Added in 1.22:** Shift X/Y, Color Zoom Spread, Echo Color, New Frame Color/Opacity, Blur and
Diffuse per echo (with X/Y %), Wrap, Bubble Shift Speed X/Y, Bubble Size X, Octaves, Seed; Blend
adds Average, Maximum, In Front, Minimum.

**Added in 1.23:** Rotate Distort.

### M_EditTools

**Native helper only.** **Random Edits** (pieces of **Segment** frames from random points within
**Range**), **Reverse Edits** (each piece backwards), **Repair Frames** (a frame unlike both
neighbours replaced by their average), **Motion Detect** (the change from the last frame, as a
matte or highlighted), **Cut To Dissolve** (a hard cut turned into a dissolve **Frames** long)
and **Field Remove** (deinterlace).

**Added in 1.22:** Edits Start Frame, Reverse All, repair a chosen First Bad Frame/Count, repair by
Motion; motion detect delay, brighter/darker only, colour, offset darks, more composite outputs; Cut
Frame, Slow In and Out, Gamma; Field "Both" (rebuild only moving areas).

**Added in 1.23:** Field Speed "Half Speed (a frame per field)" with Field Order.

**Scene cuts:** a motion-made repair frame is never morphed from two different shots.

### M_LayerMix

**Native helper only.** Combines this layer (A) with a **Second Layer** (B), at the same time;
**Swap Layers** exchanges them, **Mix** fades the result in.

* **Blend**: A over B with one of 17 **Blend Modes** (Normal, Add, Multiply, Screen, Overlay,
  Soft / Hard Light, Difference, Exclusion, Lighten, Darken, Dodge, Burn, Hue, Saturation, Color,
  Luminosity) at **Layer Opacity**.
* **Math**: add, subtract, multiply, divide, min, max, average, difference, screen, modulo,
  bounce or xor of the two colours.
* **Light Wrap**: B's light bleeds over A's edges (**Wrap Width**, **Wrap Amount**), A's onto B
  (**Flash Onto Second**); A over B, or A alone.
* **Lens Blur**: B's brightness is a lens: A is blurred (**Lens Blur**) and pushed (**Lens
  Warp**) along its slope, smoothed by **Lens Smoothness**.
* **Matte**: A takes B's alpha or luminance (inverted or not) as its matte, shrunk or grown,
  softened and roughened (**Matte Edge Noise**, **Matte Noise Size**, **Matte Noise Speed**).
* **Rack Focus**: A over B; animate **Rack** 0 → 100 % to pull focus from A to B (**Rack Blur**).
* **Convolve**: every bright point of A is stamped with B's shape (fitted into **Kernel Size**);
  **Highlight Threshold** / **Boost** make highlights count more; **Color Kernel** uses B's
  colours.

**Added in 1.22:** New blend modes: Dissolve, Subtract, Linear Burn, Linear Light, Vivid Light, Pin
Light. New math operations: Overlay, And, Or, Round. Convolve Combine gains Difference. Lights %,
Darks %, Saturation %, Hue Shift for A, B and the Result; A Blur and B Blur.

**Added in 1.23:** Rack Blur Shape (soft, or a round or 3 to 7 sided aperture).

**Added in 1.24:** Kernel Width %, Kernel Height %, Convolve Brightness %.

### M_MoCurves

**Native helper only.** Keyframe **Scale**, **Rotation** and **Shift** about **Center**: the
effect reads them at **Samples** moments across the **Shutter** (frames; **Shutter Phase** −50 %
centres it) and averages the picture at each, so the motion blur follows the curves exactly.
**Transform and Blur** moves the layer too; **Blur Only** keeps it in place. **Edges**: none,
tile or mirror.

**Added in 1.22:** Edges Top and Bottom (separate from sideways), Exposure Bias, Brightness.

### M_CleanPlate

**Native helper only.** Rebuilds a clean background: each pixel takes, from the current frame
and the **Frames** before it (every **Frame Step**), the colour closest to **Match Color**
(**Chroma Weight**: how much the hue counts against brightness). Moving things over a blue
screen, a sky or a wall disappear once they've moved off every pixel at least once.

**Scene cuts:** reading back stops at a cut, so an earlier shot never fills the background.

### M_DepthFX

**Native helper only.** Effects driven by a **Depth Layer** (a depth map: white near, black far;
**Near Is Black** flips it), such as a depth pass from a 3D render or a depth-estimation tool.
**Show Depth** shows the map. **Bokeh Shape** (Depth Blur and Defocus): Gaussian, **Disc**,
**Polygon** (**Blades**, **Bokeh Rotate**) or **Kernel Layer** (any picture's visible part, scaled to
each pixel's blur: depth-scaled convolution).

* **Depth Blur**: blurred by how far each pixel is outside the in-focus band (**Focus Distance**
  ± **Focus Range**), up to **Max Blur** (six blur sizes, blended per pixel).
* **Depth Defocus**: the same, with highlights (**Highlight Threshold**) boosted by **Highlight
  Boost** so out-of-focus lights bloom.
* **Fog Linear** (from **Fog Start** to **Fog End**) and **Fog Exponential** (**Density**), in
  **Fog Color** up to **Fog Opacity**.
* **Depth Glow**: only the bright parts inside the focus band glow (**Glow Radius**, **Glow
  Strength**).
* **Depth Composite**: this layer and a **Second Layer** with its own **Second Depth**: the
  nearer one is in front at each pixel (**Depth Softness**).

**Added in 1.22:** Near/Far Size %, Near/Far Fog %, Rel Height %, Roundness %, Glow Color, Depth
From (Brightness/Alpha).

**Added in 1.24:** Glow Width Near/Far %, Glow Color Near/Far, Bokeh Cat's Eye %, Bokeh Lens Noise %
(Disc, Polygon and Kernel Layer shapes).

### M_NightSky

The sky from **Latitude** / **Longitude** at a date and time (**Year**, **Month**, **Day**,
**Hour**, **Minute**, **GMT Offset**), looking at **Azimuth** (0° north) and **Altitude**, with
a **Field Of View**. About 90 of the brightest stars sit at their real positions (Orion, the
Big Dipper, Cassiopeia, the Southern Cross...), thousands of fainter ones down to **Magnitude
Limit**, and the **Milky Way** along the galactic plane. **Star Size**, **Star Brightness**,
**Glare** and **Streaks** for stars brighter than **Glare Magnitude**, **Twinkle**. **Time
Lapse** turns the sky (sky seconds per second). Screen, Add or the stars alone.

**Added in 1.22:** Size By Magnitude, Star Saturation, Glare Size, Glare Color, Streak
Count/Length/Rotation, Streak Magnitude Shift, Twinkle Speed.

**Added in 1.23:** Location (26 cities), Glare Height, Streak Symmetry, Twinkling Stars %, Flicker.

### M_ColorSpace

Converts **From** one colour space **To** another, like an OCIO transform: sRGB, Linear sRGB /
Rec.709, Rec.709 (gamma 2.4), Rec.2020, Rec.2020 Linear, Display P3, P3-D65 Linear, ACEScg,
ACES2065-1, ARRI LogC3 / AWG3, Sony S-Log3 / S-Gamut3.Cine, Panasonic V-Log / V-Gamut, RED
Log3G10 / REDWideGamutRGB and Cineon log, with Bradford white adaptation. **Exposure** in
linear light, **Clamp** for 8-bit output.

**Added in 1.22:** Switch From And To.

### M_TrackedWhip

**Native helper only.** A whip pan that continues the shot's own camera move: the motion over
the last **Track Frames** (of this layer or a **Track Layer**) is measured by optical flow, and
the layer whips off that way, further for faster moves with **Match Speed** (**Distance**,
**Blur**, **Easing**, **RGB Split** as in M_SwishPan).

**Added in 1.22:** all the SwishPan additions plus Rotate, Scale and Angle Offset.

**Added in 1.23:** Red/Green/Blue Blur, Offset Darks.

**Added in 1.24:** Blur Bias %.

**Scene cuts:** just after a cut the motion ahead is followed instead of the one before.

### M_LutStack

**Native helper only.** Up to three `.cube` LUT files applied in a row, each with its own
**Strength** (0 % skips it). **Footage** and **LUT Input** set the colour spaces (sRGB display
or linear); **Clamp** keeps the input in the LUT's range.

**Added in 1.22:** Footage / LUT Input also offer Gamma 2.4, Gamma 2.2, S-Log3, ARRI LogC3 (curves
only, no gamut change).

**Added in 1.23:** Spaces Rec.709 / 2020 (Camera), S-Log1, S-Log2.

### M_GlitchJitter

Twitches: with **Twitch Every Frame** (on by default) the picture jolts on every single frame,
each frame its own random twitch with a short motion-blur trail; turn it off for twitches at
random moments that jolt for a few frames and settle back. It slides
with its colour channels split and motion-blurred, punches in or out from a random point,
blurs or glows, flashes, changes colour, or jumps to another frame. Each kind is an operator
with its own on/off, **Amount %**, **Speed %** and **Seed** under the master **Amount** and
**Speed**, so one keyframe track fades the whole effect in and out. **Native helper only**
(the Time operator jumps several frames).

How the twitches come: each operator's time is cut into cells of 1 / speed seconds; each cell
holds one twitch with probability *Chance*, at a random moment inside it, with a random
strength and sign (all from hashes of the cell, the operator and the seeds, so renders repeat
and frames can be rendered in any order). A twitch snaps in over the first quarter of *Twitch
Length* and eases out over the rest. The moment is in the first half of each cell, and with
*Twitch Length* on Auto (the default) each twitch lasts until the next has arrived, so the
picture never rests: it keeps twitching for as long as the Amounts are above 0. Slide and Scale are motion-blurred across the shutter
while they move, so a twitch reads as a streak, not a cut. Slide jumps left/right or up/down
(each twitch picks one) by *Distance* × *Slide: Amount %* every time: 100 % the full 150 px,
50 % half, 0 % not at all.

The **Slide** controls come first in Effect Controls, above Amount and Speed. Every Amount %
goes from 0 to 100.

| Parameter | Default | |
|---|---|---|
| Slide (first): on/off, Amount %, Speed %, Seed, Axes, Distance, Direction, Tendency, Random Direction, RGB Split % | on, 100, 100, 0, Left/Right and Up/Down, 150 px, 90°, 0, 0°, 50 % | Jolts the picture. *Axes*: each twitch goes left/right or up/down at random, only left/right, only up/down, or along *Direction* (turned by up to *Random Direction*). Tendency +100 % always goes right/down (or along Direction), −100 % always the other way; with RGB Split red and blue slide further and less far than green. |
| Amount | 100 % | Master strength. Key it to fade the twitching in and out. |
| Speed | 4 /s | Twitches per second, before each operator's Speed %. |
| Chance % | 100 | How likely each slot holds a twitch. At 100 % it never stops twitching. |
| Twitch Length | 0 = Auto | How long a twitch lasts (fast in, slower out). Auto runs them back to back, so it never stops twitching; a number of frames leaves still gaps between twitches. |
| Operators Together | off | All operators twitch at the same moments (each with its own value). |
| Random Seed | 0 | A different pattern of twitches. |
| Motion Blur, Shutter Angle | on, 180° | Streaks Slide and Scale along their movement. |
| Blur: Amount %, Speed %, Seed, Size, Aspect, Transfer Mode, Threshold | 100, 100, 0, 12 px, 0 %, Normal, 50 | Normal blurs the picture; Add, Screen and Lighten lay the blurred light above Threshold over it (a glow twitch). Aspect −100 % blurs only across, +100 % only up and down. |
| Color: Amount %, Speed %, Seed, Hue Shift, Colorize Color, Colorize % | …, 90°, pink, 0 | Turns the colours around the grey axis and pushes them towards a colour. |
| Light: Amount %, Speed %, Seed, Exposure, Mode | …, 1.5 stops, both | Flashes brighter or darker (or only one). |
| Scale: Amount %, Speed %, Seed, Scale %, Random Anchor | …, 15 %, on | Punches bigger or smaller, from a random point of the frame or the centre. |
| Time: Amount %, Speed %, Seed, Direction, Max Frames | off, …, either, 5 | Shows a frame up to Max Frames back or forward while the twitch is up (on footage or a precomp). |
| Edges | Repeat Edge Pixels | What Scale, Slide and Blur read past the frame. |

**Added in 1.22:** New "Slices" operator (off): strips knocked sideways with each twitch: Height,
Shift, Share %, RGB Split, own Amount/Speed/Seed. Still jumps every frame.

### Presets

The presets are ordinary EffectCraft animation presets. Select a layer, move to where it should
start, and double-click the preset in **\* Animation Presets**. Its keyframes start at the
current time. The transitions (ending *Out*, *In* or *Away*) work on any layer, or on an
adjustment layer to take out the whole picture below it.

| Kind | Presets |
|---|---|
| Dissolves | Burn Away, Burn In, Magic Dissolve Out / In, Soft Dissolve Out |
| Wipes and irises | Star Iris Out, Iris Close, Iris Open In, Clock Wipe Out, Soft Wipe Right, Blinds In, Checkerboard Out |
| Tiles | Tiles Fall Away, Tiles Flip In, Tiles Shrink Out, Shatter Out |
| Light | Flash Out / In, Defocus Out / In, Glow Pulse, Light Sweep, God Rays |
| Looks | Neon Title (on a text layer), Old Film, Glitch Hit, Zoom Punch In, Heat Haze, Dream Warp |
| Glitches (on footage or a precomp for the Time operator) | Glitch Jitter, Glitch Burst (a one-second burst), Glitch Slide RGB, Glitch Punch (scale punches and flashes), Glitch Time Skip (jumps of up to 8 frames) |
| Motion and time (on footage or a precomp; on an adjustment layer, pick the clip in Motion Source / Source Layer) | Smooth Motion Blur, Slow Motion 50%, Speed Ramp (100 → 20 → 100 %) |
| Backgrounds (on a solid) | Sunset Gradient, Smoke Background, Marble Background |

Positions in the presets (Light Sweep's path, God Rays' source, the gradient's ends) are for a
1920 × 1080 layer. On another size, adjust them in Effect Controls after applying.

## M_Looks: building a look

One effect that holds a whole look, built from **22 tools in 5 stages**. The stages run in the
order light meets them, from the scene to the screen:

| Stage | Tools |
|---|---|
| 1 · Scene (changes to the scene itself) | Light Spot (a round area brighter or darker, in stops), Skin Soften (smooths skin-coloured areas only, keeping edges) |
| 2 · Filter (in front of the lens) | Mist (a diffusion filter: highlights bloom, a little haze), Grad Filter (graduated ND / colour, angle, centre, softness), Color Temp (warming / cooling, tint) |
| 3 · Optics (the lens) | Vignette, Chromatic Aberration, Lens Distortion (barrel / pincushion), Edge Blur (blur growing towards the edges), Halation (red-orange glow around bright areas) |
| 4 · Capture (sensor or film) | Exposure (stops), Highlight Roll-off, Film Curve (an S-curve with toe and shoulder that keeps mid grey), Grain (size, amount, shadow / highlight balance, colour) |
| 5 · Grade (after capture) | Lift Gamma Gain (levels and colour wheels), Curves (master, R, G, B), Hue/Saturation (+ vibrance), Color Range (hue / saturation / lightness of one range of hues), Contrast (+ pivot), Teal & Orange, Sharpen, LUT (a `.cube` file) |

In Effect Controls each tool is a checkbox (off at first: a new M_Looks changes nothing) with
its **Strength** (0–100 %) and its **Order** within its stage, then its own settings, all named
`Tool: Setting`. Each stage starts with a `[n] STAGE: stage on` checkbox that switches the
whole stage. **Mix** blends the finished look with the original. (EffectCraft shows plug-in
parameters as one list, without fold-out groups, so the stage checkboxes are the headings.)

**Footage.** Stages 1–4 work in linear light, as light does: the picture is decoded from its
sRGB / Rec. 709 encoding first, so exposure doubles light, glows add it and filters multiply
it. The Grade stage works on encoded values, as grading controls and LUTs expect. If the
project uses *Linearize Working Space*, set **Footage** to *Linear*.

**LUT.** Paste the path of a `.cube` file (1D or 3D, any size up to 128³, with or without
`DOMAIN_MIN` / `DOMAIN_MAX`) into *LUT: .cube File*; Explorer's *Copy as path* (with its quotes)
works. The file is read once and again whenever it changes. A LUT that is on but can't be read
shows a warning sign on the effect and leaves the picture alone.

**Speed.** Tools that are off cost nothing; the per-pixel tools run fused in one pass; blurs
run on reduced-resolution copies. At 1080p in the helper: a Grade-only look about 45 ms a
frame, *M_Warm 16mm* about 170 ms, every tool on about 265 ms (a quarter of that in a
Half-resolution preview).

**10 looks** are in Effects & Presets ▸ \* Animation Presets: **M_Desert Gold** (warm, golden
highlights, soft film), **M_Night Teal** (cool night, teal shadows, warm lights with
halation), **M_Bleached Memory** (desaturated, contrasty, faded blacks), **M_Warm 16mm** (film
grain, halation, soft edges, vignette), **M_Soft Mist** (diffusion and haze), **M_Steel Blue**
(cold, desaturated), **M_Faded Polaroid** (lifted, tinted shadows, creamy highlights),
**M_Neon Noir** (dark, saturated magenta and blue), **M_Golden Hour** (low warm sun, tobacco
grad), **M_Clean Punch** (crisp commercial contrast and colour). Each is just M_Looks with a
stack of tools switched on: apply one, then change any tool.

The maths of every tool is written at the top of `effects/looks/src/lib.rs`.

**Added in 1.22:** Halation: Combine (Add, Screen, Halation Only).

**Added in 1.23:** a Tint tool (Grade stage) and Halation Color Spread.

**Added in 1.24:** Skin Soften: Reduce Shine, Shine Saturation, Shine Threshold, Soften Shadows,
Shadow Threshold; Halation: Inside Softness, Edge Band Width, Edge Band Falloff.

## Similar effects

What each effect is closest to in better-known tools (the installer prints this table after
installing, and `.\install.ps1 -List` prints it on its own):

| Majestic VFX | Closest to | Made by |
|---|---|---|
| M_BloomGlow | Sapphire S_Glow | Boris FX |
| M_LightRays | Sapphire S_Rays | Boris FX |
| M_NeonEdges | Sapphire S_GlowEdges | Boris FX |
| M_CameraFlare | Sapphire S_LensFlare / S_LensFlareAutoTrack | Boris FX |
| M_SpeedBlur | Sapphire S_BlurMotion | Boris FX |
| M_NoiseWarp | Sapphire S_WarpBubble | Boris FX |
| M_ChromaSplit | Sapphire S_DistortRGB | Boris FX |
| M_EmulsionGrain | Sapphire S_Grain | Boris FX |
| M_LensVignette | Sapphire S_Vignette | Boris FX |
| M_ColorRamp | Sapphire S_Gradient | Boris FX |
| M_PatternMaker | Sapphire S_Clouds / S_Texture | Boris FX |
| M_ShapeReveal | Sapphire S_WipeCircle (shape wipes) | Boris FX |
| M_NoiseReveal | Sapphire S_WipeClouds | Boris FX |
| M_TileScatter | Sapphire S_DissolveTiles | Boris FX |
| M_BlowoutFade | Sapphire S_DissolveGlow | Boris FX |
| M_ColorTweak | Sapphire S_HueSatBright / S_Gamma / S_Invert / S_Threshold | Boris FX |
| M_ToneMap | Sapphire S_DuoTone / S_TriTone / S_QuadTone | Boris FX |
| M_LensWarp | Sapphire S_WarpBubble2 / S_WarpVortex / S_WarpFishEye | Boris FX |
| M_Kaleido | Sapphire S_Kaleido / S_KaleidoRadial | Boris FX |
| M_HalfTone | Sapphire S_HalfTone / S_HalfToneColor | Boris FX |
| M_Mosaic | Sapphire S_Mosaic / S_FlysEye | Boris FX |
| M_EdgeStyle | Sapphire S_EdgeDetect / S_Emboss | Boris FX |
| M_Shake | Sapphire S_Shake | Boris FX |
| M_Blur | Sapphire S_Blur / S_BlurChannels / S_BlurChroma | Boris FX |
| M_Sharpen | Sapphire S_Sharpen / S_Median / S_BandPass | Boris FX |
| M_Glint | Sapphire S_Glint / S_GlintRainbow / S_Streaks | Boris FX |
| M_GlowFX | Sapphire S_GlowRainbow / S_GlowRings / S_GlowDarks | Boris FX |
| M_FilmDamage | Sapphire S_FilmDamage | Boris FX |
| M_VideoDamage | Sapphire S_VHSDamage / S_TVDamage / S_JpegDamage | Boris FX |
| M_PixelSort | Sapphire S_PixelSort | Boris FX |
| M_TimeTools | Sapphire S_Trails / S_TimeWarpRGB / S_TimeSlice | Boris FX |
| M_Dissolve | Sapphire S_Dissolve / S_DissolveBlur / S_DissolveSpeckle | Boris FX |
| M_WipeShapes | Sapphire S_WipeWedge / S_WipeRings / S_WipeCells | Boris FX |
| M_SwishPan | Sapphire S_SwishPan / S_WhipLash | Boris FX |
| M_Lightning | Sapphire S_Zap / S_ZapTo / S_ZapFrom | Boris FX |
| M_Sparkles | Sapphire S_Sparkles / S_SparklesColor | Boris FX |
| M_Grid | Sapphire S_Grid | Boris FX |
| M_LightLeak | Sapphire S_LightLeak | Boris FX |
| M_DropShadow | Sapphire S_DropShadow | Boris FX |
| M_PaintStyle | Sapphire S_BrushOil / S_Cartoon / S_Crosshatch | Boris FX |
| M_Textures | Sapphire S_Texture* (Plasma, Moire, Spots ...) | Boris FX |
| M_CloudsFX | Sapphire S_CloudsMultColor / S_CloudsPerspective | Boris FX |
| M_Aurora | Sapphire S_Aurora | Boris FX |
| M_Scramble | Sapphire S_Diffuse / S_TileScramble / S_StripSlide | Boris FX |
| M_VintageColor | Sapphire S_VintageColor2Strip / 3Strip | Boris FX |
| M_Deflicker | Sapphire S_FlickerRemove / S_FlickerMatch | Boris FX |
| M_Feedback | Sapphire S_Feedback | Boris FX |
| M_LightDissolve | Sapphire S_DissolveGlow / S_DissolveRays / S_DissolveLensFlare | Boris FX |
| M_MotionTransition | Sapphire S_CardFlip / S_FilmRoll / S_TVChannelChange | Boris FX |
| M_Defocus | Sapphire S_AdvancedDefocus / S_DefocusPrism | Boris FX |
| M_EdgeBlur | Sapphire S_EdgeAwareBlur / S_EdgeBlur / S_Deband | Boris FX |
| M_WarpTools | Sapphire S_WarpCornerPin / S_WarpPerspective / S_InfiniteZoom | Boris FX |
| M_Zebra | Sapphire S_Zebrafy / S_Hotspots / S_ClampChroma | Boris FX |
| M_Lighting | Sapphire S_SpotLight / S_Light3D | Boris FX |
| M_BokehLights | Sapphire S_BokehLights / S_Flashbulbs | Boris FX |
| M_Caustics | Sapphire S_Caustics | Boris FX |
| M_Dust | Sapphire S_Dust / S_GrainStatic | Boris FX |
| M_MuzzleFlash | Sapphire S_MuzzleFlash | Boris FX |
| M_Shape | Sapphire S_Shape | Boris FX |
| M_Grunge | Sapphire S_Grunge | Boris FX |
| M_EditTools | Sapphire S_RandomEdits / S_RepairFrames / S_MotionDetect | Boris FX |
| M_MatteOps | Sapphire S_MatteOps | Boris FX |
| M_Luna | Sapphire S_Luna | Boris FX |
| M_PrismLens | Sapphire S_PrismLens | Boris FX |
| M_PointGradient | Sapphire S_GradientMulti | Boris FX |
| M_LaserBeam | Sapphire S_LaserBeam | Boris FX |
| M_NightSky | Sapphire S_NightSky | Boris FX |
| M_ColorSpace | Sapphire S_OCIOTransform | Boris FX |
| M_TrackedWhip | Sapphire S_MochaWhip | Boris FX |
| M_LayerMix | Sapphire S_Layer / S_MathOps / S_EdgeFlash / S_DistortBlur / S_RackDfComp / S_ConvolveComp | Boris FX |
| M_LutStack | Sapphire S_ColorFuse | Boris FX |
| M_MoCurves | Sapphire S_BlurMoCurves | Boris FX |
| M_CleanPlate | Sapphire S_NearestColor | Boris FX |
| M_DepthFX | Sapphire S_ZBlur / S_ZDefocus / S_ZFogLinear / S_ZFogExponential / S_ZGlow / S_ZComp | Boris FX |
| M_FlowMotionBlur | ReelSmart Motion Blur (RSMB) | RE:Vision Effects |
| M_FlowRetime | Twixtor | RE:Vision Effects |
| M_GlitchJitter | Twitch | Video Copilot |
| M_Looks | Magic Bullet Looks | Maxon (Red Giant) |
| M_EaseGraph | Flow (curve editor panel) | aescripts |

The full list of Sapphire's 298 effects, each marked done, partly done or left, is in
[SAPPHIRE COVERAGE.md](../SAPPHIRE%20COVERAGE.md).

Product names are their owners' trademarks, shown for comparison only. Majestic VFX is not
affiliated with them; every effect is written from public techniques and uses none of their
code, presets or artwork.

## M_EaseGraph: the curve editor

A panel for shaping how keyframes ease. There are two ways to open it:

* **Window ▸ Majestic VFX ▸ M_EaseGraph.jsx** docks it like any panel; it opens again at the next
  launch if it was open when you quit.
* **File ▸ Scripts ▸ Majestic VFX ▸ M_EaseGraph.jsx** opens it as a floating window. This one takes a
  keyboard shortcut, which makes it the quick way: give it a key once (**Edit ▸ Keyboard
  Shortcuts**, search *M_EaseGraph*, it is under *File ▸ Scripts*; the first key you set makes
  EffectCraft copy its default shortcuts into a *Custom* preset), then select keyframes and
  press the key.

Either way it opens showing the curve of the selected keyframes. When an M_EaseGraph is open
already (docked or floating), the key doesn't open a second one: the open one reads the
selected keys again.

EffectCraft's keyframe right-click menu is built into the app, and scripts can't add to it, so
the key is the closest thing to a right-click entry a plug-in can offer.

1. Select keyframes in the Timeline (two or more on any properties and layers, or one).
2. Shape the curve: **drag the two orange handles** in the graph, click one of **My curves**, or
   type or paste four numbers in **Bezier** (`0.42, 0, 0.58, 1`, or a CSS
   `cubic-bezier(.42,0,.58,1)`).
3. Click **Apply** (the yellow button), or **double-click** one of My curves to apply it at once.

| Control | What it does |
|---|---|
| Graph | Time runs left to right from the first key to the second, the value from the bottom line (first key) to the top line (second key). The orange dots are the outgoing handle of the first key and the incoming handle of the second. Above the top line or below the bottom one is overshoot. **Shift** while dragging puts the handle flat on the nearer of the two lines: the bottom one (the first key's level) or the top one (the second key's). **Ctrl** moves the other handle as its mirror image (a symmetric curve), **Alt** snaps to steps of 0.05. |
| Bezier | The curve as x1, y1, x2, y2 (the handles' positions). Copy it to keep it, or paste one in. |
| Readout | The same curve in EffectCraft's Keyframe Velocity terms: each side's influence and its speed relative to the segment's average speed (`Out 50% × 0` = 50 % influence, at rest). |
| Reverse | The same motion backwards: the in and out sides swap. |
| Linear | Back to a straight line, applied as Linear interpolation. |
| Speed | Also draws the speed (green), highest at the top line. |
| Ease | Which sides of each selected key get the curve: **In-Out** (both), **In** (only the incoming side, with the curve's second half) or **Out** (only the outgoing side, with the first half). A side is eased when there is a key next to it, selected or not; that neighbour isn't changed. |
| Live | Applies to the selected keys after every change: each drag, typed curve or click in My curves (each is one undo step). |
| Apply / Read Keys | Ease the selected keys / take the curve of the first selected key and its neighbour into the editor, to adjust or save it. |
| My curves | Only the curves you saved (it starts empty). Click one to load it, double-click to apply it; with **Apply with one click** a single click applies. Hover over one for its name. |
| Save / Rename / Delete | Keep the working curve in My curves under the typed name (saving under an existing name updates it), rename or delete the one you clicked. |

How it applies: one curve fits any pair of keys, whatever their times and values. It is scaled to
each segment, for each dimension of values like Scale, along the motion path for Position (so
the object moves along its path with that timing), and as overall progress for shapes. Every
apply is one undo step, and the keys stay selected so you can try another curve. Roving keys
are skipped (turn Roving off to ease them). A key's influence can't go below 0.1 %, so handles
are kept a hair inside the graph's ends.

Your curves and the panel's options are kept in EffectCraft's script settings
(`%APPDATA%\EffectCraft\script_settings.json`, section *Majestic EaseGraph*), so they stay
when you update or uninstall Majestic VFX; curves saved with 1.7.0 are still there. The maths is
explained at the top of `panels/M_EaseGraph.jsx`.

It can't make curves with several bends (a bounce or an elastic wobble needs more keyframes),
and it has no import or export of the library as a file (EffectCraft scripts have no file
dialogs); copy curves through the Bezier field instead.

## Things to know

* **Light stays inside the layer.** In EffectCraft 0.24, WebAssembly plug-ins can't enlarge a
  layer's buffer. A text layer's buffer is larger than its letters but not always the whole
  composition, and footage and solids stop exactly at their edges. For glows, rays and flares
  that should fill the frame, use an **adjustment layer** above the picture. In **Fast** mode,
  these effects grow the layer by as far as they reach, so nothing is cut off at the edge of a
  logo, an image or a small solid: M_BloomGlow, M_GlowFX, M_NeonEdges, M_Glint, M_LightRays,
  M_DropShadow, M_Blur, M_Defocus, M_SpeedBlur, M_MatteOps and M_Shake (with an *Edges* control,
  only when it's set to Transparent). That is the one place Fast and Standard can look different.
* **Speed.** EffectCraft runs plug-ins in a sandboxed interpreter (no native code, no GPU), so
  in Standard mode they're slower than built-in effects. Fast mode runs the same code as
  machine code on every core. EffectCraft has no GPU interface for plug-ins or helpers, so
  neither mode uses the GPU. At the defaults, a 1920 × 1080 frame takes about:

  | Effect | Standard | Fast (12 threads) | Notes (Standard) |
  |---|---|---|---|
  | M_BloomGlow | 1.1 s | 8 ms | 5–6 s with a radius under about 50 px and 5–6 Blur Layers |
  | M_LightRays | 2.3 s | 23 ms | |
  | M_NeonEdges | 1.1 s | 17 ms | |
  | M_CameraFlare | 0.6 s | 5 ms | 1.5 s with 16 rays and 16 ghosts |
  | M_SpeedBlur | 1.4 s | 25 ms | Directional, at any length or angle. Zoom and Spin about 3.5 s. |
  | M_NoiseWarp | 0.8 s | 10 ms | |
  | M_ChromaSplit | 1.6 s | 17 ms | |
  | M_EmulsionGrain | 1.5 s | 19 ms | 3 s with large grain |
  | M_LensVignette | 0.2 s | 2 ms | |
  | M_ColorRamp | 0.4 s | 3 ms | |
  | M_PatternMaker | 1.1 s | 10 ms | Cells 2 s, Cracks 2.5 s, up to 5.5 s with 8 octaves at full Roughness |
  | M_ShapeReveal | 0.3 s | 2 ms | |
  | M_NoiseReveal | 0.9 s | 10 ms | 3 s with 8 octaves of Detail |
  | M_TileScatter | 0.4 s | 7 ms | 0.8 s with a few large tiles all moving |
  | M_BlowoutFade | 1.5 s | 12 ms | Defocus 0.8 s; Flash + Defocus with a wide glow and blur 1.8 s |
  | M_GlitchJitter | 1 s | 63 ms | Up to 5 s in a slot where every operator fires with a large blur |
  | M_FlowMotionBlur | (helper) | 35 ms | Optical flow both ways is most of it. |
  | M_FlowRetime | (helper) | 42 ms | An in-between frame by Motion Flow; whole frames and Frame Blend take a few ms |

  The transitions take no time at all at exactly 0 % and 100 %.

  All of them stay well inside EffectCraft's per-frame budget. Previews at Half or Quarter
  resolution are roughly 4× and 16× faster. Fast mode's numbers come from
  `effectcraft-helper-majestic.exe --bench`, which includes making the time effects' test
  frames. Set `MAJESTIC_THREADS` to limit its threads (the result is identical at any thread
  count). The two time effects run in the helper in both modes, so they're equally fast in
  either.
* **Web build.** EffectCraft's browser version doesn't run plug-ins; use the desktop app.
* **Colour depth.** 8 and 16 bpc projects clamp the result to 0–1 after the effect. 32 bpc
  projects keep over-range light (use Add blend mode for HDR glows, rays and flares).

## Testing with effectcraft-cli

`tools\smoke.ps1` loads the built plug-ins into the installed EffectCraft for one session (it
installs nothing). It applies each effect to a suitable layer (text, a solid, or an adjustment
layer) and saves one frame of each to `out\smoke_*.png` (`smoke_bloom.png`, `smoke_flare.png`,
`smoke_pattern.png`, the transitions half way through in `smoke_reveal.png`,
`smoke_dissolve.png`, `smoke_tiles.png` and `smoke_blowout.png`, and the time effects on moving
text in `smoke_motionblur.png`, `smoke_glitch.png` and `smoke_retime.png`). M_FlowMotionBlur and
M_FlowRetime run from a temporary copy of the helper under its time-only name, as in the
Standard install. It finds `effectcraft-cli.exe` where EffectCraft installs it (per user, or in
Program Files; `-Cli` names another):

```powershell
.\build.ps1
.\tools\smoke.ps1
.\tools\smoke.ps1 -Helper     # the same with the native helper (out\smoke_helper_*.png)
```

`-Helper` points `EFFECTCRAFT_HELPER_PATH` at `dist\MajesticVFX-Helper` for that run only and
uses `effect.helpers.scan`, so nothing is installed either. The two sets of frames match to
within 1/255.

`tools\check_presets.py` applies every preset to an adjustment layer over grey text (Neon Title
to the text) and saves its middle frame to `out\presets\`. `--sheet` adds a contact sheet, and
`--helper` makes it about 6× faster:

```powershell
python tools\check_presets.py --helper --sheet
```

To drive it yourself, write the steps as JSON and run them with `effectcraft-cli run --empty
--commands steps.json --json`. This one keyframes a flare across the frame on an adjustment
layer, saves the project, reopens it and renders a frame:

```json
[
  {"command": "effect.plugins.load", "params": {"folder": "<this folder>/dist/MajesticVFX"}},
  {"command": "comp.new", "params": {"name": "Test", "width": 1280, "height": 720, "frameRate": 30, "duration": 2}},
  {"command": "layer.newText", "params": {"text": "MAJESTIC", "size": 220, "fill": "#ffffff", "position": [640, 430]}},
  {"command": "layer.newAdjustment", "params": {"name": "Flare"}},
  {"command": "effect.apply", "params": {"effect": "M_CameraFlare"}},
  {"command": "prop.addKey", "params": {"layer": "#1", "path": "effects/#1/source", "time": 0, "value": [200, 150]}},
  {"command": "prop.addKey", "params": {"layer": "#1", "path": "effects/#1/source", "time": 2, "value": [1100, 250]}},
  {"command": "file.saveAs", "params": {"path": "D:/flare.ecproj"}},
  {"command": "file.open", "params": {"path": "D:/flare.ecproj"}},
  {"command": "prop.get", "params": {"layer": "#1", "path": "effects/#1/source", "time": 1}},
  {"command": "comp.saveFrameAs", "params": {"path": "D:/flare.png", "time": 1, "transparent": false}},
  {"command": "effect.plugins.list", "params": {}}
]
```

More examples, with property ids from the tables in each effect's `src/lib.rs`:

* Cracked-mud texture on a solid: `layer.newSolid {"color": "#808080"}`, `effect.apply
  {"effect": "M_PatternMaker"}`, then `prop.set` `effects/#1/pattern` to `6`.
* Gradient-filled title: on a text layer, `effect.apply {"effect": "M_ColorRamp"}` and
  `prop.set` `effects/#1/composite` to `1` (Fill Layer Shape).
* Zoom blur: `prop.set` `effects/#1/type` to `1` and `effects/#1/zoom` to `30`.
* Burn a title away over a second: on the text layer, `effect.apply {"effect":
  "M_NoiseReveal"}`, `prop.set` `effects/#1/edgeStyle` to `2`, then `prop.addKey`
  `effects/#1/progress` with `{"time": 0, "value": 0}` and `{"time": 1, "value": 100}`.
  Swap the two values to burn it in instead.
* Star iris out of the whole composition: on an adjustment layer, `effect.apply {"effect":
  "M_ShapeReveal"}`, `prop.set` `effects/#1/shape` to `5` and `effects/#1/count` to `5`, and
  key `effects/#1/progress` from 0 to 100.
* Motion blur on moving text: on the text layer, `effect.apply {"effect":
  "ec.distort.transform"}` and key `effects/#1/position` (say `[300, 360]` at 0 s and
  `[980, 360]` at 1 s), then `effect.apply {"effect": "M_FlowMotionBlur"}`. Set
  `effects/#2/view` to `1` to see the vectors.
* Motion blur on an adjustment layer: `layer.newAdjustment`, `effect.apply {"effect":
  "M_FlowMotionBlur"}`, then `prop.set` `effects/#1/source` to the clip's layer id (the `id`
  that `comp.info` lists for it).
* Speed ramp (with the helper: `effect.helpers.scan` first, with `EFFECTCRAFT_HELPER_PATH`
  pointing at `dist\MajesticVFX-Helper` for a test run): on footage, `effect.apply {"effect":
  "M_FlowRetime"}` and key `effects/#1/speed` 100 → 20 → 100.
* Glitch every beat: `effect.apply {"effect": "M_GlitchJitter"}`, `prop.set`
  `effects/#1/chance` to `100`; `effects/#1/rate` sets the beats per second.

Property paths are `effects/#<n>/<id>`: `n` is the effect's position on the layer (1 = first).
`effect.plugins.list` reports each plug-in's `error`, which should be `null`.

## Building from source

You need Rust (stable, via rustup). `build.ps1` adds the `wasm32-unknown-unknown` target if
it's missing.

```powershell
.\build.ps1            # build into dist\MajesticVFX (plug-ins) and dist\MajesticVFX-Helper (helper)
.\build.ps1 -Test      # run the tests first
.\build.ps1 -Package   # also make dist\MajesticVFX-<version>-Windows and its .zip
cargo test             # unit tests and golden-image tests
python tools\make_presets.py   # remake dist\MajesticVFX-Presets with the installed EffectCraft
```

Every build first checks that `Install Majestic VFX.cmd` will install the whole pack, and stops,
naming what is missing, otherwise:
- each crate in `effects\` must be a plug-in in `install.ps1`'s `$Effects` or a helper-only
  effect, and the native helper must serve it;
- each panel in `panels\` must be in `$Panels`;
- every preset in `tools\make_presets.py` must exist (a missing one is made).

The repository's own `Install Majestic VFX.cmd` always installs the latest build.

The package holds the plug-ins, the helper, the presets, the M_EaseGraph panel
(`MajesticVFX-Panels`; the installer puts it in both the Window and the File ▸ Scripts menus), `install.ps1` with its two `.cmd` launchers, and `READ ME FIRST.txt` (from
`tools\INSTALL.txt`).

* `panels/M_EaseGraph.jsx` is the curve editor, a ScriptUI panel on After Effects' documented
  scripting API as EffectCraft implements it. `python tools\test_ease_graph.py` tests it: it runs
  `panels/M_EaseGraph.tests.jsx` (46 checks of the maths, Shift's snapping, saved curves and
  easing real keys: 1-D, Scale, Position along its path, overshoot, In / Out sides, roving keys,
  undo), then drives the panel through EffectCraft's `scriptui.*` commands (drags with Shift and
  Ctrl, typing, the yellow Apply, My curves, reading the keys on opening and on a second run,
  Live, Save / Rename / Delete, a resize). `python tools\test_ease_graph_gui.py` opens the
  desktop app on a temporary settings folder with the panel installed, gives the File ▸ Scripts
  entry a key and presses it, and drives the panel with real mouse drags and clicks over
  EffectCraft's control port, floating and docked, saving screenshots to `out\easegraph`.
  Neither touches your own settings.

* `majestic-core/` holds the shared code: the plug-in ABI (`abi.rs`), parameters and manifests
  (`params.rs`), Gaussian blur (`blur.rs`), the resolution pyramid (`pyramid.rs`) and the
  pyramid glow (`glow.rs`), bilinear sampling (`sample.rs`), hashing and gradient noise
  (`noise.rs`), thresholds and blending (`color.rs`), generator compositing and dither
  (`fill.rs`), the transition threshold shared by the reveals (`transition.rs`), dense
  optical flow and the motion-path blur (`flow.rs`), neighbouring frames and the time host
  for time effects (`time.rs`), fast float
  helpers including `sin` and `atan2` approximations (`fast.rs`), row-band threading for the
  native helper (`par.rs`, serial in WebAssembly, so the results are identical) and test
  helpers (`testing.rs`).
* `helper/` is the native helper: its own Cargo workspace that links every effect crate and
  speaks EffectCraft's external-helper protocol (`docs/external-helpers.md` in EffectCraft).
  `helper/src/padding.rs` says how much room each effect needs round a small layer, and
  `helper/src/main.rs` explains the protocol handling, the `input_at` /
  `layer_input` / `params_at` callbacks (with nested renders served while it waits) and the
  time-only name.
  `cargo test` in `helper/` runs protocol tests against a scripted EffectCraft.
* `tools/make_presets.py` builds each preset in a 1920 × 1080 composition with the
  installed EffectCraft and saves it with `anim.savePreset`, so the files are exactly what
  EffectCraft writes.
* `effects/<name>/` holds one plug-in each, with `src/lib.rs` (the effect) and `src/tests.rs`.
  `effects/flow-motion-blur` and `effects/flow-retime` are libraries only (the helper links
  them; there is no `.wasm`: their layer parameters need plug-in API 2, which WebAssembly
  plug-ins can't use).
* **Golden-image tests** render a fixed test card and compare a 4 × 4-block 8-bit summary
  against pinned values (±2 per channel, so they pass on any machine). After an intended change
  to an effect's look, re-pin with
  `$env:MAJESTIC_GOLDEN_PRINT=1; cargo test -p majestic-bloom-glow golden -- --nocapture` and
  paste the printed table into that effect's `tests.rs`.
* `tools/bench` runs a plug-in in the same interpreter EffectCraft uses (wasmi, with fuel
  metering) and reports instructions per pixel and time:
  `cargo run --release --manifest-path tools/bench/Cargo.toml -- target/wasm32-unknown-unknown/release/majestic_camera_flare.wasm 1920 1080 rays=16`.
* `tools/bench_effectcraft.py standard|fast` times the effects inside EffectCraft itself
  (`MAJESTIC_HELPER` picks another helper program to time). `effectcraft-helper-majestic.exe
  --check` prints a checksum of every effect at its defaults and at each option: save the list
  before a speed-up and compare it after, to see that no picture changed (`--check M_Glint
  folder` also saves that effect's pictures there). Optical flow
  (M_FlowMotionBlur, M_FlowRetime, one M_TimeTools mode) varies slightly with the split.
* To look for crashes, hangs and broken pixels: `effectcraft-helper-majestic.exe --stress 2000`
  renders every effect with random and extreme settings (add effect names to test only those), and
  `--worst 90` lists the settings that take more than 90 ms at 1080p. `tools/bench` with
  `--sweep <plugin.wasm>` checks each setting's end against EffectCraft's time and memory limits,
  and with `--mix 250 <plugin.wasm>` that many random combinations of settings.
* To look for mistakes that never crash: `effectcraft-helper-majestic.exe --audit 300` lists
  controls that change nothing in any of 300 random settings, and settings whose half-size
  preview looks unlike the full picture. Not every line is a mistake: grain, moiré and very thin
  lines always differ a little.

## Licence

MIT OR Apache-2.0.
