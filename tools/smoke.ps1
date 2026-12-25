# Smoke test with the installed EffectCraft: loads the plug-ins in dist\MajesticVFX for this session
# only (nothing is installed), applies each effect and saves a frame of each to
# out\smoke_*.png. Prints any plug-in errors.
#
#   .\build.ps1; .\tools\smoke.ps1
#
# With -Helper it uses the native helper in dist\MajesticVFX-Helper instead (found through
# EFFECTCRAFT_HELPER_PATH for this run only) and saves out\smoke_helper_*.png. Without it,
# M_FlowMotionBlur and M_FlowRetime (which only a helper can run) come from a temporary copy of
# the helper under its time-only name, as in the Standard install.
param(
    # Default: EffectCraft installed per user, else for everyone.
    [string]$Cli = '',
    [switch]$Helper
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dist = Join-Path $root 'dist\MajesticVFX'
$out = Join-Path $root 'out'
if (-not $Cli) {
    $Cli = @("$env:LOCALAPPDATA\Programs\ArtCraft\EffectCraft\effectcraft-cli.exe",
        "$env:ProgramFiles\ArtCraft\EffectCraft\effectcraft-cli.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Cli -or -not (Test-Path $Cli)) { throw "effectcraft-cli not found at $Cli (pass -Cli <path>)" }
if (-not (Test-Path $dist)) { throw "no $dist yet: run .\build.ps1 first" }
$helperExe = Join-Path $root 'dist\MajesticVFX-Helper\effectcraft-helper-majestic.exe'
if (-not (Test-Path $helperExe)) { throw "no $helperExe yet: run .\build.ps1 first" }
$prefix = if ($Helper) { 'smoke_helper_' } else { 'smoke_' }
New-Item -ItemType Directory -Force $out | Out-Null

# JSON wants forward slashes.
$d = $dist -replace '\\', '/'
$o = $out -replace '\\', '/'
$comp = '{"command":"comp.new","params":{"name":"Smoke","width":1280,"height":720,"frameRate":30,"duration":2,"background":"#000000"}},'
$text = '{"command":"layer.newText","params":{"text":"MAJESTIC","size":220,"fill":"#ffffff","position":[640,430]}},'
# A mid-grey solid with white text over it, and an adjustment layer on top to carry the effect
# (grain and vignettes need a picture under them, not transparency).
$picture = '{"command":"layer.newSolid","params":{"color":"#7a7a7a"}},' + $text + '{"command":"layer.newAdjustment","params":{"name":"Fx"}},'
# Text with an adjustment layer above: for light that should fill the whole frame.
$overText = $text + '{"command":"layer.newAdjustment","params":{"name":"Fx"}},'
# A plain solid, for generators.
$solid = '{"command":"layer.newSolid","params":{"color":"#7a7a7a"}},'
# Text moving right (a Transform effect keyed 300 -> 980 px over a second), for the effects that
# read other frames; their effect is the second on the layer.
$moving = $text + '{"command":"effect.apply","params":{"effect":"ec.distort.transform"}},' +
    '{"command":"prop.addKey","params":{"layer":"#1","path":"effects/#1/position","time":0,"value":[300,360]}},' +
    '{"command":"prop.addKey","params":{"layer":"#1","path":"effects/#1/position","time":1,"value":[980,360]}},'

# Each case: output name, layers, effect, extra property values (path suffix = value JSON), time
# and, when it isn't the first, the effect's index on the layer.
$cases = @(
    @('bloom', $text, 'M_BloomGlow', @{}, 0),
    @('chroma', $text, 'M_ChromaSplit', @{ 'fringe' = '20' }, 0),
    @('rays', $text, 'M_LightRays', @{ 'source' = '[640,120]' }, 0),
    @('speed', $text, 'M_SpeedBlur', @{ 'length' = '120' }, 0),
    @('zoom', $text, 'M_SpeedBlur', @{ 'type' = '1'; 'zoom' = '30' }, 0),
    @('spin', $text, 'M_SpeedBlur', @{ 'type' = '2'; 'spin' = '25' }, 0),
    @('warp', $text, 'M_NoiseWarp', @{ 'amount' = '30' }, 0.5),
    @('grain', $picture, 'M_EmulsionGrain', @{ 'amount' = '60' }, 0.5),
    @('vignette', $picture, 'M_LensVignette', @{ 'amount' = '80' }, 0),
    @('neon', $text, 'M_NeonEdges', @{}, 0),
    @('flare', $overText, 'M_CameraFlare', @{ 'source' = '[300,180]' }, 0),
    @('ramp', $solid, 'M_ColorRamp', @{ 'shape' = '1'; 'useMiddle' = 'true'; 'start' = '[640,360]'; 'end' = '[1100,360]' }, 0),
    @('pattern', $solid, 'M_PatternMaker', @{ 'pattern' = '6'; 'lowColor' = '[0.1,0.05,0.02,1]'; 'highColor' = '[0.9,0.75,0.55,1]' }, 0.5),
    # Transitions, half way: on an adjustment layer they take the whole picture out to the
    # black background.
    @('reveal', $picture, 'M_ShapeReveal', @{ 'progress' = '50'; 'shape' = '5'; 'edgeWidth' = '4' }, 0),
    @('dissolve', $picture, 'M_NoiseReveal', @{ 'progress' = '50'; 'edgeStyle' = '2' }, 0),
    @('tiles', $picture, 'M_TileScatter', @{ 'progress' = '45'; 'style' = '2' }, 0),
    @('blowout', $picture, 'M_BlowoutFade', @{ 'progress' = '60' }, 0),
    @('colortweak', $picture, 'M_ColorTweak', @{ 'hue' = '90'; 'saturation' = '160' }, 0),
    @('tonemap', $picture, 'M_ToneMap', @{}, 0),
    @('lenswarp', $picture, 'M_LensWarp', @{ 'mode' = '1'; 'radius' = '400'; 'amount' = '40' }, 0),
    @('kaleido', $picture, 'M_Kaleido', @{ 'mode' = '1'; 'size' = '160' }, 0),
    @('halftone', $picture, 'M_HalfTone', @{ 'ink' = '1' }, 0),
    @('mosaic', $picture, 'M_Mosaic', @{ 'mode' = '1'; 'gap' = '2' }, 0),
    @('edgestyle', $picture, 'M_EdgeStyle', @{ 'mode' = '3'; 'strength' = '300' }, 0),
    @('shake', $picture, 'M_Shake', @{ 'amplitude' = '40' }, 0.5),
    @('blur', $picture, 'M_Blur', @{ 'mode' = '2'; 'size' = '20' }, 0),
    @('sharpen', $picture, 'M_Sharpen', @{ 'amount' = '250' }, 0),
    @('glint', $overText, 'M_Glint', @{ 'threshold' = '60'; 'rainbow' = 'true' }, 0),
    @('glowfx', $text, 'M_GlowFX', @{ 'threshold' = '40'; 'radius' = '150' }, 0),
    @('filmdamage', $picture, 'M_FilmDamage', @{ 'dust' = '120'; 'hair' = '100' }, 0.5),
    @('videodamage', $picture, 'M_VideoDamage', @{}, 0.5),
    @('pixelsort', $picture, 'M_PixelSort', @{ 'lower' = '0'; 'upper' = '90' }, 0),
    @('dissolve', $picture, 'M_Dissolve', @{ 'progress' = '50'; 'style' = '9' }, 0),
    @('wipeshapes', $picture, 'M_WipeShapes', @{ 'progress' = '40'; 'pattern' = '5'; 'edgeWidth' = '6' }, 0),
    @('swishpan', $picture, 'M_SwishPan', @{ 'progress' = '35' }, 0),
    @('lightning', $solid, 'M_Lightning', @{}, 0.3),
    @('sparkles', $picture, 'M_Sparkles', @{ 'count' = '200'; 'size' = '30' }, 0.3),
    @('grid', $picture, 'M_Grid', @{ 'style' = '2' }, 0),
    @('lightleak', $picture, 'M_LightLeak', @{}, 1.0),
    @('paintstyle', $picture, 'M_PaintStyle', @{ 'mode' = '1' }, 0),
    @('textures', $solid, 'M_Textures', @{ 'kind' = '9'; 'colorful' = 'true' }, 0.5),
    @('cloudsfx', $solid, 'M_CloudsFX', @{ 'style' = '1' }, 0.5),
    @('aurora', $solid, 'M_Aurora', @{}, 0.5),
    @('scramble', $picture, 'M_Scramble', @{ 'mode' = '1'; 'size' = '40' }, 0),
    @('vintagecolor', $picture, 'M_VintageColor', @{ 'mode' = '5' }, 0),
    @('lightdissolve', $picture, 'M_LightDissolve', @{ 'progress' = '45'; 'style' = '6' }, 0),
    @('motiontransition', $picture, 'M_MotionTransition', @{ 'progress' = '40' }, 0),
    @('defocus', $overText, 'M_Defocus', @{ 'radius' = '25'; 'blades' = '6' }, 0),
    @('edgeblur', $picture, 'M_EdgeBlur', @{ 'radius' = '10' }, 0),
    @('warptools', $picture, 'M_WarpTools', @{ 'mode' = '1' }, 0),
    @('zebra', $picture, 'M_Zebra', @{ 'level' = '80' }, 0),
    @('lighting', $picture, 'M_Lighting', @{}, 0),
    @('bokehlights', $picture, 'M_BokehLights', @{}, 0.5),
    @('caustics', $solid, 'M_Caustics', @{}, 0.5),
    @('dust', $picture, 'M_Dust', @{ 'count' = '400'; 'size' = '5' }, 0.5),
    @('muzzleflash', $picture, 'M_MuzzleFlash', @{}, 0),
    @('shape', $picture, 'M_Shape', @{ 'shape' = '3'; 'stroke' = '6' }, 0),
    @('grunge', $picture, 'M_Grunge', @{}, 0),
    @('pointgradient', $solid, 'M_PointGradient', @{ 'on4' = 'true' }, 0),
    @('laserbeam', $picture, 'M_LaserBeam', @{ 'atmosphere' = '60'; 'breakup' = '40' }, 0.3),
    @('multitone', $picture, 'M_ToneMap', @{ 'tones' = '5'; 'softness' = '0' }, 0),
    @('softfocus', $picture, 'M_Blur', @{ 'mode' = '3'; 'size' = '30' }, 0),
    @('polarwrap', $picture, 'M_Kaleido', @{ 'mode' = '5'; 'size' = '400' }, 0),
    @('diffuse', $picture, 'M_Dissolve', @{ 'progress' = '40'; 'style' = '16' }, 0),
    @('nightsky', $solid, 'M_NightSky', @{ 'combine' = '2' }, 0),
    @('colorspace', $picture, 'M_ColorSpace', @{ 'to' = '9' }, 0),
    @('ringbokeh', $overText, 'M_Defocus', @{ 'radius' = '25'; 'bokehStyle' = '1' }, 0),
    @('ultraglow', $text, 'M_GlowFX', @{ 'mode' = '7'; 'threshold' = '40' }, 0),
    @('edgerays', $text, 'M_LightRays', @{ 'from' = '3' }, 0),
    @('filmkit', $picture, 'M_FilmDamage', @{ 'flashes' = '150'; 'fade' = '50'; 'sprockets' = 'true'; 'grain' = '30' }, 0.7),
    @('romantile', $picture, 'M_Mosaic', @{ 'mode' = '5'; 'size' = '50'; 'gap' = '3' }, 0),
    @('digitaldamage', $picture, 'M_VideoDamage', @{ 'mode' = '4' }, 0.3),
    @('brushstrokes', $picture, 'M_PaintStyle', @{ 'mode' = '5' }, 0),
    @('pencil', $picture, 'M_EdgeStyle', @{ 'mode' = '9' }, 0),
    @('puddle', $picture, 'M_LensWarp', @{ 'mode' = '8'; 'height' = '12' }, 0.4),
    @('matteops', $text, 'M_MatteOps', @{ 'grow' = '12'; 'noise' = '8' }, 0.5),
    @('luna', $solid, 'M_Luna', @{ 'center' = '[900,220]' }, 0),
    @('prismlens', $overText, 'M_PrismLens', @{ 'threshold' = '40' }, 0),
    @('glowdist', $text, 'M_GlowFX', @{ 'mode' = '5'; 'threshold' = '40'; 'radius' = '120' }, 0),
    @('swish3d', $picture, 'M_MotionTransition', @{ 'progress' = '40'; 'style' = '8' }, 0),
    @('dropshadow', $text, 'M_DropShadow', @{ 'distance' = '20'; 'opacity' = '90'; 'color' = '[1,0.35,0.1,1]' }, 0),
    # Effects that read the other frames.
    @('motionblur', $moving, 'M_FlowMotionBlur', @{ 'shutter' = '360' }, 0.5, 2),
    @('glitch', $picture, 'M_GlitchJitter', @{ 'chance' = '100' }, 0.5),
    @('retime', $moving, 'M_FlowRetime', @{ 'speed' = '25' }, 1.1, 2),
    @('timetools', $moving, 'M_TimeTools', @{ 'echoes' = '6'; 'step' = '2'; 'echoBlend' = '0' }, 0.6, 2),
    @('deflicker', $moving, 'M_Deflicker', @{ 'frames' = '2' }, 0.5, 2),
    @('edittools', $moving, 'M_EditTools', @{ 'mode' = '3' }, 0.5, 2),
    @('mocurves', $moving, 'M_MoCurves', @{ 'shutter' = '2' }, 0.5, 2),
    @('cleanplate', $moving, 'M_CleanPlate', @{ 'frames' = '20'; 'match' = '[0,0,0,1]' }, 0.8, 2),
    @('pixelmosh', $moving, 'M_TimeTools', @{ 'mode' = '7'; 'moshEvery' = '30' }, 0.6, 2),
    @('trackedwhip', $moving, 'M_TrackedWhip', @{ 'progress' = '40' }, 0.5, 2),
    @('feedback', $moving, 'M_Feedback', @{ 'echoes' = '10'; 'zoom' = '108'; 'blend' = '2' }, 0.6, 2),
    # M_Looks (helper only): a few tools from four stages.
    @('looks', $picture, 'M_Looks', @{ 'tempOn' = '1'; 'vigOn' = '1'; 'filmOn' = '1'; 'grainOn' = '1'; 'lggOn' = '1'; 'liftLevel' = '8' }, 0.5)
)
$steps = @('{"command":"effect.helpers.scan","params":{}},')
if (-not $Helper) { $steps = @("{`"command`":`"effect.plugins.load`",`"params`":{`"folder`":`"$d`"}},") + $steps }
foreach ($c in $cases) {
    $steps += $comp + $c[1]
    $steps += "{`"command`":`"effect.apply`",`"params`":{`"effect`":`"$($c[2])`"}},"
    $fx = if ($c.Count -gt 5) { $c[5] } else { 1 }
    foreach ($k in $c[3].Keys) {
        $steps += "{`"command`":`"prop.set`",`"params`":{`"layer`":`"#1`",`"path`":`"effects/#$fx/$k`",`"value`":$($c[3][$k])}},"
    }
    $steps += "{`"command`":`"comp.saveFrameAs`",`"params`":{`"path`":`"$o/$prefix$($c[0]).png`",`"time`":$($c[4]),`"transparent`":false}},"
}
$steps += '{"command":"effect.plugins.list","params":{}}'
$file = Join-Path $out 'smoke_steps.json'
Set-Content -Path $file -Value ("[`n" + ($steps -join "`n") + "`n]") -Encoding utf8
$watch = [Diagnostics.Stopwatch]::StartNew()
$retimeDir = Join-Path $env:TEMP ('majestic-smoke-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
# Clean settings, so that an installed Majestic VFX does not answer instead of this build.
$oldConfig = $env:EFFECTCRAFT_CONFIG_DIR
$env:EFFECTCRAFT_CONFIG_DIR = "$retimeDir-settings"
if ($Helper) {
    $env:EFFECTCRAFT_HELPER_PATH = $helperExe
} else {
    New-Item -ItemType Directory $retimeDir | Out-Null
    Copy-Item $helperExe (Join-Path $retimeDir 'effectcraft-helper-majestic-time.exe')
    $env:EFFECTCRAFT_HELPER_PATH = $retimeDir
}
try {
    $result = & $Cli run --empty --commands $file --json | Out-String
} finally {
    $env:EFFECTCRAFT_CONFIG_DIR = $oldConfig
    Remove-Item "$retimeDir-settings" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item Env:EFFECTCRAFT_HELPER_PATH -ErrorAction SilentlyContinue
    if (Test-Path $retimeDir) { Remove-Item $retimeDir -Recurse -Force -ErrorAction SilentlyContinue }
}
$watch.Stop()
$errors = [regex]::Matches($result, '"error":"[^"]*"') | ForEach-Object { $_.Value }
if ($errors -or $LASTEXITCODE -ne 0) {
    Write-Host 'Problems:' -ForegroundColor Red
    $errors | ForEach-Object { Write-Host "  $_" }
    if (-not $errors) { Write-Host $result }
    exit 1
}
$names = ($cases | ForEach-Object { "$prefix$($_[0]).png" }) -join ', '
Write-Host ("OK in {0:N1} s: out\ {1}" -f $watch.Elapsed.TotalSeconds, $names)
