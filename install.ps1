# Installs (or removes) the Majestic VFX effect pack for EffectCraft in one go.
#
# Double-click "Install Majestic VFX.cmd" for a menu, or run it from PowerShell:
#
#   .\install.ps1                       menu
#   .\install.ps1 -Mode Standard        all 78 effects + presets + the M_EaseGraph panel:
#                                       WebAssembly plug-ins, and a small helper
#                                       for the 4 helper-only effects
#   .\install.ps1 -Mode Fast            all 78 effects in the native helper + presets + panel
#                                       (recommended: about 20x faster renders)
#   .\install.ps1 -Uninstall            remove everything Majestic VFX installed
#   .\install.ps1 -List                 the table of effects and what each is closest to
#   .\install.ps1 -Update -Launch       update in the mode already installed (from Standard, it offers Fast),
#                                       then start EffectCraft: "Start EffectCraft with
#                                       Majestic VFX.cmd" does this
#
# Options: -NoHelper (Standard without the helper: no M_FlowMotionBlur, M_FlowRetime,
# M_GlitchJitter, M_Looks),
# -NoAutoStart (don't set EFFECTCRAFT_HELPERS, see below), -NoPresets, -NoPanel.
#
# What goes where (the same folders EffectCraft itself uses):
#   Standard  64 M_*.wasm    -> <settings folder>\Plug-ins
#             effectcraft-helper-majestic-time.exe -> <settings folder>\helpers
#               (the helper under another name: it then offers only M_FlowMotionBlur,
#               M_FlowRetime, M_GlitchJitter and M_Looks, the effects a WebAssembly plug-in
#               can't do: the first three read frames at any time (the Flow effects also other
#               layers' frames, which is what makes them work on adjustment layers), and
#               M_Looks reads .cube LUT files)
#   Fast      effectcraft-helper-majestic.exe (all 78 effects) -> <settings folder>\helpers
#   Presets   Majestic VFX - *.ecpreset and the M_Looks looks (M_Desert Gold.ecpreset ...)
#               -> Documents\EffectCraft\Presets
#   Panel     M_EaseGraph.jsx -> <settings folder>\Scripts\ScriptUI Panels\Majestic VFX
#               (a keyframe curve editor: Window > Majestic VFX > M_EaseGraph.jsx)
#             the same M_EaseGraph.jsx -> <settings folder>\Scripts\Majestic VFX
#               (File > Scripts > Majestic VFX > M_EaseGraph.jsx: opens it floating on the selected
#               keys; it takes a keyboard shortcut in Edit > Keyboard Shortcuts)
# The settings folder is EFFECTCRAFT_CONFIG_DIR when set, EffectCraftData beside a portable
# EffectCraft, else %APPDATA%\EffectCraft. Presets go to EC_PRESETS_DIR when set.
#
# The two modes register the same effect ids, so installing one removes the other. Only files
# with Majestic VFX's own names are touched (including the ones older versions installed); nothing
# else in those folders is changed.
#
# Helpers are native programs, so EffectCraft starts them at launch only when the user
# environment variable EFFECTCRAFT_HELPERS=1 is set (otherwise Effect > Scan for Effect Helpers
# starts them, once per session). Both modes install a helper, so the installer sets it, which
# makes every effect appear by itself when EffectCraft opens. It starts every helper installed
# for EffectCraft, not just Majestic VFX's. -NoAutoStart leaves it alone. Uninstall removes it again
# when no other helper is left.
param(
    [ValidateSet('', 'Standard', 'Fast')][string]$Mode = '',
    [switch]$Uninstall,
    [switch]$NoPresets,
    # Leave out the M_EaseGraph panel (the curve editor), in the Window and File > Scripts menus.
    [switch]$NoPanel,
    # Standard mode without the helper (M_FlowMotionBlur, M_FlowRetime, M_GlitchJitter and
    # M_Looks are then not installed). -NoRetime is its 1.5.0 name.
    [Alias('NoRetime')][switch]$NoHelper,
    # Don't set EFFECTCRAFT_HELPERS (then use Effect > Scan for Effect Helpers each session).
    [switch]$NoAutoStart,
    # Accepted for 1.5.0 scripts; starting helpers automatically is now the default.
    [switch]$AutoStartHelpers,
    [switch]$NoPause,
    # Only print the table of effects (nothing is installed).
    [switch]$List,
    # Install again in the mode that is installed now (Fast when there is none), without the
    # menu; from Standard it offers to switch to Fast.
    [switch]$Update,
    # Start EffectCraft after a successful install (and don't wait for Enter).
    [switch]$Launch,
    # Where to install; the defaults are EffectCraft's own folders (see above).
    [string]$ConfigDir = '',
    [string]$PresetsDir = '',
    # Where EFFECTCRAFT_HELPERS is written ('Process' is for tests).
    [ValidateSet('User', 'Process')][string]$EnvScope = 'User'
)

$ErrorActionPreference = 'Stop'
$Version = '1.25.0'
$HelperExe = 'effectcraft-helper-majestic.exe'
$TimeExe = 'effectcraft-helper-majestic-time.exe'
# What 1.5.0 installed that this version does differently: the retime-only helper (now the time
# helper) and M_FlowMotionBlur as a plug-in (now in the helper, for adjustment layers).
$OldExes = @('effectcraft-helper-majestic-retime.exe')
$Effects = @('M_BloomGlow', 'M_ChromaSplit', 'M_LightRays', 'M_SpeedBlur', 'M_NoiseWarp',
    'M_EmulsionGrain', 'M_LensVignette', 'M_NeonEdges', 'M_CameraFlare', 'M_ColorRamp',
    'M_PatternMaker', 'M_ShapeReveal', 'M_NoiseReveal', 'M_TileScatter', 'M_BlowoutFade',
    'M_ColorTweak', 'M_ToneMap', 'M_LensWarp', 'M_Kaleido', 'M_HalfTone', 'M_Mosaic', 'M_EdgeStyle', 'M_Shake',
    'M_Blur', 'M_Sharpen', 'M_Glint', 'M_GlowFX', 'M_FilmDamage', 'M_VideoDamage', 'M_PixelSort',
    'M_Dissolve', 'M_WipeShapes', 'M_SwishPan', 'M_Lightning', 'M_Sparkles', 'M_Grid', 'M_LightLeak', 'M_DropShadow',
    'M_PaintStyle', 'M_Textures', 'M_CloudsFX', 'M_Aurora', 'M_Scramble', 'M_VintageColor',
    'M_LightDissolve', 'M_MotionTransition', 'M_Defocus', 'M_EdgeBlur', 'M_WarpTools', 'M_Zebra',
    'M_Lighting', 'M_BokehLights', 'M_Caustics', 'M_Dust', 'M_MuzzleFlash', 'M_Shape', 'M_Grunge',
    'M_MatteOps', 'M_Luna', 'M_PrismLens', 'M_PointGradient', 'M_LaserBeam', 'M_NightSky', 'M_ColorSpace')
# Plug-ins older versions installed for effects that are now in the helper (removed on install).
$OldWasm = @('M_FlowMotionBlur', 'M_GlitchJitter')
# The effects only the helper has (Standard installs a copy of the helper for them).
$HelperOnly = @('M_FlowMotionBlur', 'M_FlowRetime', 'M_GlitchJitter', 'M_TimeTools', 'M_Deflicker', 'M_Feedback', 'M_EditTools',
    'M_LayerMix', 'M_LutStack', 'M_MoCurves', 'M_CleanPlate', 'M_DepthFX', 'M_TrackedWhip', 'M_Looks')
$TimeEffects = 'M_FlowMotionBlur, M_FlowRetime, M_GlitchJitter, M_TimeTools, M_Deflicker, M_Feedback, M_EditTools, M_LayerMix, M_LutStack, M_MoCurves, M_CleanPlate, M_DepthFX, M_TrackedWhip and M_Looks'
# The M_Looks looks: preset files named after the look (the other presets are "Majestic VFX - *").
$LookPresets = @('M_Desert Gold', 'M_Night Teal', 'M_Bleached Memory', 'M_Warm 16mm', 'M_Soft Mist',
    'M_Steel Blue', 'M_Faded Polaroid', 'M_Neon Noir', 'M_Golden Hour', 'M_Clean Punch')
# Each Majestic VFX effect and the better-known effect it is closest to, for reference. Other
# products' names are their owners' trademarks; Majestic VFX is not affiliated with them and uses
# none of their code, presets or artwork (every effect is written from public techniques).
$Similar = [ordered]@{
    'M_BloomGlow'      = @('Sapphire S_Glow', 'Boris FX')
    'M_LightRays'      = @('Sapphire S_Rays', 'Boris FX')
    'M_NeonEdges'      = @('Sapphire S_GlowEdges', 'Boris FX')
    'M_CameraFlare'    = @('Sapphire S_LensFlare / S_LensFlareAutoTrack', 'Boris FX')
    'M_SpeedBlur'      = @('Sapphire S_BlurMotion', 'Boris FX')
    'M_NoiseWarp'      = @('Sapphire S_WarpBubble', 'Boris FX')
    'M_ChromaSplit'    = @('Sapphire S_DistortRGB', 'Boris FX')
    'M_EmulsionGrain'  = @('Sapphire S_Grain', 'Boris FX')
    'M_LensVignette'   = @('Sapphire S_Vignette', 'Boris FX')
    'M_ColorRamp'      = @('Sapphire S_Gradient', 'Boris FX')
    'M_PatternMaker'   = @('Sapphire S_Clouds / S_Texture', 'Boris FX')
    'M_ShapeReveal'    = @('Sapphire S_WipeCircle (shape wipes)', 'Boris FX')
    'M_NoiseReveal'    = @('Sapphire S_WipeClouds', 'Boris FX')
    'M_TileScatter'    = @('Sapphire S_DissolveTiles', 'Boris FX')
    'M_BlowoutFade'    = @('Sapphire S_DissolveGlow', 'Boris FX')
    'M_ColorTweak'     = @('Sapphire S_HueSatBright / S_Gamma / S_Invert / S_Threshold', 'Boris FX')
    'M_ToneMap'        = @('Sapphire S_DuoTone / S_TriTone / S_QuadTone', 'Boris FX')
    'M_LensWarp'       = @('Sapphire S_WarpBubble2 / S_WarpVortex / S_WarpFishEye', 'Boris FX')
    'M_Kaleido'        = @('Sapphire S_Kaleido / S_KaleidoRadial', 'Boris FX')
    'M_HalfTone'       = @('Sapphire S_HalfTone / S_HalfToneColor', 'Boris FX')
    'M_Mosaic'         = @('Sapphire S_Mosaic / S_FlysEye', 'Boris FX')
    'M_EdgeStyle'      = @('Sapphire S_EdgeDetect / S_Emboss', 'Boris FX')
    'M_Shake'          = @('Sapphire S_Shake', 'Boris FX')
    'M_Blur'           = @('Sapphire S_Blur / S_BlurChannels / S_BlurChroma', 'Boris FX')
    'M_Sharpen'        = @('Sapphire S_Sharpen / S_Median / S_BandPass', 'Boris FX')
    'M_Glint'          = @('Sapphire S_Glint / S_GlintRainbow / S_Streaks', 'Boris FX')
    'M_GlowFX'         = @('Sapphire S_GlowRainbow / S_GlowRings / S_GlowDarks', 'Boris FX')
    'M_FilmDamage'     = @('Sapphire S_FilmDamage', 'Boris FX')
    'M_VideoDamage'    = @('Sapphire S_VHSDamage / S_TVDamage / S_JpegDamage', 'Boris FX')
    'M_PixelSort'      = @('Sapphire S_PixelSort', 'Boris FX')
    'M_TimeTools'      = @('Sapphire S_Trails / S_TimeWarpRGB / S_TimeSlice', 'Boris FX')
    'M_Dissolve'       = @('Sapphire S_Dissolve / S_DissolveBlur / S_DissolveSpeckle', 'Boris FX')
    'M_WipeShapes'     = @('Sapphire S_WipeWedge / S_WipeRings / S_WipeCells', 'Boris FX')
    'M_SwishPan'       = @('Sapphire S_SwishPan / S_WhipLash', 'Boris FX')
    'M_Lightning'      = @('Sapphire S_Zap / S_ZapTo / S_ZapFrom', 'Boris FX')
    'M_Sparkles'       = @('Sapphire S_Sparkles / S_SparklesColor', 'Boris FX')
    'M_Grid'           = @('Sapphire S_Grid', 'Boris FX')
    'M_LightLeak'      = @('Sapphire S_LightLeak', 'Boris FX')
    'M_DropShadow'     = @('Sapphire S_DropShadow', 'Boris FX')
    'M_PaintStyle'     = @('Sapphire S_BrushOil / S_Cartoon / S_Crosshatch', 'Boris FX')
    'M_Textures'       = @('Sapphire S_Texture* (Plasma, Moire, Spots ...)', 'Boris FX')
    'M_CloudsFX'       = @('Sapphire S_CloudsMultColor / S_CloudsPerspective', 'Boris FX')
    'M_Aurora'         = @('Sapphire S_Aurora', 'Boris FX')
    'M_Scramble'       = @('Sapphire S_Diffuse / S_TileScramble / S_StripSlide', 'Boris FX')
    'M_VintageColor'   = @('Sapphire S_VintageColor2Strip / 3Strip', 'Boris FX')
    'M_Deflicker'      = @('Sapphire S_FlickerRemove / S_FlickerMatch', 'Boris FX')
    'M_Feedback'       = @('Sapphire S_Feedback', 'Boris FX')
    'M_LightDissolve'  = @('Sapphire S_DissolveGlow / S_DissolveRays / S_DissolveLensFlare', 'Boris FX')
    'M_MotionTransition'= @('Sapphire S_CardFlip / S_FilmRoll / S_TVChannelChange', 'Boris FX')
    'M_Defocus'        = @('Sapphire S_AdvancedDefocus / S_DefocusPrism', 'Boris FX')
    'M_EdgeBlur'       = @('Sapphire S_EdgeAwareBlur / S_EdgeBlur / S_Deband', 'Boris FX')
    'M_WarpTools'      = @('Sapphire S_WarpCornerPin / S_WarpPerspective / S_InfiniteZoom', 'Boris FX')
    'M_Zebra'          = @('Sapphire S_Zebrafy / S_Hotspots / S_ClampChroma', 'Boris FX')
    'M_Lighting'       = @('Sapphire S_SpotLight / S_Light3D', 'Boris FX')
    'M_BokehLights'    = @('Sapphire S_BokehLights / S_Flashbulbs', 'Boris FX')
    'M_Caustics'       = @('Sapphire S_Caustics', 'Boris FX')
    'M_Dust'           = @('Sapphire S_Dust / S_GrainStatic', 'Boris FX')
    'M_MuzzleFlash'    = @('Sapphire S_MuzzleFlash', 'Boris FX')
    'M_Shape'          = @('Sapphire S_Shape', 'Boris FX')
    'M_Grunge'         = @('Sapphire S_Grunge', 'Boris FX')
    'M_EditTools'      = @('Sapphire S_RandomEdits / S_RepairFrames / S_MotionDetect', 'Boris FX')
    'M_MatteOps'       = @('Sapphire S_MatteOps', 'Boris FX')
    'M_Luna'           = @('Sapphire S_Luna', 'Boris FX')
    'M_PrismLens'      = @('Sapphire S_PrismLens', 'Boris FX')
    'M_PointGradient'  = @('Sapphire S_GradientMulti', 'Boris FX')
    'M_LaserBeam'      = @('Sapphire S_LaserBeam', 'Boris FX')
    'M_NightSky'       = @('Sapphire S_NightSky', 'Boris FX')
    'M_ColorSpace'     = @('Sapphire S_OCIOTransform', 'Boris FX')
    'M_TrackedWhip'    = @('Sapphire S_MochaWhip', 'Boris FX')
    'M_LayerMix'       = @('Sapphire S_Layer / S_MathOps / S_EdgeFlash / S_DistortBlur / S_RackDfComp / S_ConvolveComp', 'Boris FX')
    'M_LutStack'       = @('Sapphire S_ColorFuse', 'Boris FX')
    'M_MoCurves'       = @('Sapphire S_BlurMoCurves', 'Boris FX')
    'M_CleanPlate'     = @('Sapphire S_NearestColor', 'Boris FX')
    'M_DepthFX'        = @('Sapphire S_ZBlur / S_ZDefocus / S_ZFogLinear / S_ZFogExponential / S_ZGlow / S_ZComp', 'Boris FX')
    'M_FlowMotionBlur' = @('ReelSmart Motion Blur (RSMB)', 'RE:Vision Effects')
    'M_FlowRetime'     = @('Twixtor', 'RE:Vision Effects')
    'M_GlitchJitter'   = @('Twitch', 'Video Copilot')
    'M_Looks'          = @('Magic Bullet Looks', 'Maxon (Red Giant)')
    'M_EaseGraph'      = @('Flow (curve editor panel)', 'aescripts')
}
# ScriptUI panels: listed under Window > Majestic VFX, and (the same files) under File > Scripts >
# Majestic VFX, where they take keyboard shortcuts.
$Panels = @('M_EaseGraph.jsx')

function Write-Step([string]$text) { Write-Host "  $text" }

# Read-Host, upper-cased and trimmed; '' when there's no more input.
function Read-Answer([string]$prompt) { return "$(Read-Host $prompt)".Trim().ToUpper() }

function Stop-WithPause([int]$code) {
    if (-not $NoPause -and [Environment]::UserInteractive -and $Host.Name -eq 'ConsoleHost') {
        Write-Host ''
        Read-Host 'Press Enter to close' | Out-Null
    }
    exit $code
}

# --- where the files come from: next to this script (a release folder) or dist\ (the repo)
function Find-Payload([string]$name) {
    foreach ($base in @($PSScriptRoot, (Join-Path $PSScriptRoot 'dist'))) {
        $p = Join-Path $base $name
        if (Test-Path $p) { return $p }
    }
    return $null
}

# The folders EffectCraft may be installed in (per user, or for everyone).
function Get-AppDirs {
    $dirs = @()
    if ($env:LOCALAPPDATA) { $dirs += (Join-Path $env:LOCALAPPDATA 'Programs\ArtCraft\EffectCraft') }
    if ($env:ProgramFiles) { $dirs += (Join-Path $env:ProgramFiles 'ArtCraft\EffectCraft') }
    return $dirs
}

# --- where EffectCraft keeps things (mirrors EffectCraft's own lookup)
function Get-SettingsDir {
    if ($ConfigDir) { return $ConfigDir }
    $custom = [Environment]::GetEnvironmentVariable('EFFECTCRAFT_CONFIG_DIR')
    if (-not $custom) { $custom = [Environment]::GetEnvironmentVariable('EFFECTCRAFT_CONFIG_DIR', 'User') }
    if ($custom) { return $custom }
    foreach ($app in Get-AppDirs) {
        foreach ($marker in @('portable.txt', 'EffectCraft.portable')) {
            if (Test-Path (Join-Path $app $marker)) { return (Join-Path $app 'EffectCraftData') }
        }
    }
    return (Join-Path $env:APPDATA 'EffectCraft')
}

function Get-PresetsDir {
    if ($PresetsDir) { return $PresetsDir }
    $custom = [Environment]::GetEnvironmentVariable('EC_PRESETS_DIR')
    if ($custom) { return $custom }
    $homeDir = if ($env:HOME) { $env:HOME } else { $env:USERPROFILE }
    return (Join-Path $homeDir 'Documents\EffectCraft\Presets')
}

function Remove-IfThere([string]$path) {
    if (Test-Path $path) {
        try { Remove-Item $path -Force }
        catch { throw "cannot remove $path (is EffectCraft still open?): $($_.Exception.Message)" }
        return $true
    }
    return $false
}

# Removes Majestic VFX's plug-ins (this version's and older ones); returns how many were there.
function Remove-Wasm([string]$plugins) {
    $n = 0
    foreach ($e in $Effects + $OldWasm) { if (Remove-IfThere (Join-Path $plugins "$e.wasm")) { $n++ } }
    return $n
}

# Removes the named Majestic VFX helpers (old names too); true when one was there.
function Remove-Helpers([string]$helpers, [string[]]$names) {
    $removed = $false
    foreach ($n in $names + $OldExes) { if (Remove-IfThere (Join-Path $helpers $n)) { $removed = $true } }
    return $removed
}

# Majestic VFX's preset files in `dir`: every "Majestic VFX - *" one, and the looks by their exact names.
function Get-MajesticPresets([string]$dir) {
    $files = @(Get-ChildItem -LiteralPath $dir -Filter 'Majestic VFX - *.ecpreset' -File -ErrorAction SilentlyContinue)
    foreach ($n in $LookPresets) {
        $f = Join-Path $dir "$n.ecpreset"
        if (Test-Path -LiteralPath $f) { $files += Get-Item -LiteralPath $f }
    }
    return $files
}

function Remove-Presets([string]$presets) {
    if (-not (Test-Path $presets)) { return 0 }
    $files = @(Get-MajesticPresets $presets)
    $files | ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force }
    return $files.Count
}

function Install-Presets([string]$presets) {
    $src = Find-Payload 'MajesticVFX-Presets'
    if (-not $src) { Write-Step 'No presets in this package: skipped.'; return }
    New-Item -ItemType Directory -Force $presets | Out-Null
    $old = Remove-Presets $presets
    $files = @(Get-MajesticPresets $src)
    # Without the helper (-NoHelper) the looks would name an effect that isn't installed.
    if ($Mode -eq 'Standard' -and $NoHelper) {
        $files = @($files | Where-Object { $LookPresets -notcontains $_.BaseName })
    }
    $files | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $presets -Force }
    $note = if ($old) { " (replaced $old)" } else { '' }
    $looks = @($files | Where-Object { $LookPresets -contains $_.BaseName }).Count
    Write-Step "$($files.Count) presets ($looks of them M_Looks looks) -> $presets$note"
}

# The table of effects: each Majestic VFX effect, what it is closest to, and who makes that.
function Show-Effects([string[]]$installed) {
    Write-Host ''
    Write-Host '  The Majestic VFX effects, and the better-known effect each is closest to:'
    Write-Host ''
    $row = '  {0,-17} {1,-37} {2}'
    Write-Host ($row -f 'Majestic VFX', 'Closest to', 'Made by')
    Write-Host ($row -f ('-' * 16), ('-' * 36), ('-' * 18))
    foreach ($k in $Similar.Keys) {
        $mark = if ($installed -and $installed -notcontains $k) { '   (not installed)' } else { '' }
        Write-Host (($row -f $k, $Similar[$k][0], $Similar[$k][1]) + $mark)
    }
    Write-Host ''
    Write-Host '  Product names are their owners'' trademarks, shown for comparison. Majestic VFX is not' -ForegroundColor DarkGray
    Write-Host '  affiliated with them and uses none of their code, presets or artwork.' -ForegroundColor DarkGray
}

# The Majestic VFX panels: Scripts\ScriptUI Panels\Majestic VFX (Window menu) and Scripts\Majestic VFX
# (File > Scripts) in the settings folder.
function Remove-Files([string]$dir, [string[]]$names) {
    $n = 0
    foreach ($p in $names) { if (Remove-IfThere (Join-Path $dir $p)) { $n++ } }
    # The folder too when nothing else is in it.
    if ((Test-Path $dir) -and -not (Get-ChildItem -LiteralPath $dir -Force)) { Remove-Item -LiteralPath $dir -Force }
    return $n
}

function Remove-Panels {
    return (Remove-Files $panelDir $Panels) + (Remove-Files $scriptDir $Panels)
}

# Copies the files `names` of the package's MajesticVFX-Panels folder (or the source's panels folder)
# to `dir`; returns how many.
function Copy-PanelFiles([string]$dir, [string[]]$names) {
    $files = @()
    foreach ($p in $names) {
        $src = Find-Payload "MajesticVFX-Panels\$p"
        if (-not $src) { $src = Find-Payload "panels\$p" }
        if (-not $src) { Write-Step "$p is not in this package: skipped."; continue }
        $files += $src
    }
    if (-not $files.Count) { return 0 }
    New-Item -ItemType Directory -Force $dir | Out-Null
    $files | ForEach-Object { Copy-Item -LiteralPath $_ -Destination $dir -Force }
    return $files.Count
}

function Install-Panels {
    if (Copy-PanelFiles $panelDir $Panels) { Write-Step "M_EaseGraph panel (Window > Majestic VFX > M_EaseGraph.jsx) -> $panelDir" }
    if (Copy-PanelFiles $scriptDir $Panels) {
        Write-Step "and File > Scripts > Majestic VFX > M_EaseGraph.jsx (give it a key in Edit > Keyboard Shortcuts) -> $scriptDir"
    }
}

function Test-EffectCraftRunning {
    return [bool](Get-Process -Name 'effectcraft' -ErrorAction SilentlyContinue)
}

# Majestic VFX helper processes still running although EffectCraft isn't (left behind when
# EffectCraft was ended, for example after a crash). They would keep the helper's file locked
# and the install would fail; they serve nobody, so they are stopped. Returns how many.
function Stop-OrphanHelpers {
    $names = @($HelperExe, $TimeExe) + $OldExes | ForEach-Object { $_.Replace('.exe', '') }
    $procs = @(Get-Process -Name $names -ErrorAction SilentlyContinue)
    foreach ($p in $procs) {
        try { Stop-Process -Id $p.Id -Force -ErrorAction Stop } catch {}
    }
    if ($procs.Count) { Start-Sleep -Milliseconds 500 }
    return $procs.Count
}

# EffectCraft's program, for -Launch.
function Find-EffectCraft {
    foreach ($d in Get-AppDirs) {
        $exe = Join-Path $d 'effectcraft.exe'
        if (Test-Path $exe) { return $exe }
    }
    return $null
}

# Helpers EffectCraft would find besides Majestic VFX's: in the settings folder, next to the app, or
# in EFFECTCRAFT_HELPER_PATH.
function Get-OtherHelpers([string]$helpers) {
    $places = @($helpers) + (Get-AppDirs | ForEach-Object { Join-Path $_ 'helpers' })
    $found = @()
    foreach ($dir in $places) {
        $found += @(Get-ChildItem -LiteralPath $dir -Filter 'effectcraft-helper-*' -Recurse -File -ErrorAction SilentlyContinue)
    }
    $extra = [Environment]::GetEnvironmentVariable('EFFECTCRAFT_HELPER_PATH')
    if (-not $extra) { $extra = [Environment]::GetEnvironmentVariable('EFFECTCRAFT_HELPER_PATH', 'User') }
    return [bool]($found.Count -or $extra)
}

if ($List) {
    Show-Effects @()
    exit 0
}

# -Update: the mode that is installed now (Fast when there is none). From Standard it offers
# Fast; -NoPause (scripts) asks nothing and stays.
if ($Update -and -not $Mode -and -not $Uninstall) {
    $standard = @($Effects | Where-Object { Test-Path (Join-Path (Get-SettingsDir) "Plug-ins\$_.wasm") }).Count
    $Mode = if ($standard) { 'Standard' } else { 'Fast' }
    if ($standard -and -not $NoPause) {
        Write-Host ''
        Write-Host '  You have the Standard install, which runs the effects in a slow sandbox.' -ForegroundColor Yellow
        Write-Host '  Fast runs the same effects as a native program on all processor cores.'
        if ((Read-Answer '  Press Enter to switch to Fast, or type N to stay on Standard') -notlike 'N*') { $Mode = 'Fast' }
    }
}

# --- menu when nothing was asked for
if (-not $Mode -and -not $Uninstall) {
    Write-Host ''
    Write-Host "  Majestic VFX $Version for EffectCraft"
    Write-Host '  ------------------------------'
    Write-Host '  1  Standard  all 78 effects: WebAssembly plug-ins (slower), plus a small'
    Write-Host "               helper program for $TimeEffects"
    Write-Host '  2  Fast      all 78 effects in the native helper, much faster (recommended)'
    Write-Host '               (both also install the presets, the M_Looks looks and the'
    Write-Host '               M_EaseGraph curve panel)'
    Write-Host '  3  Uninstall Majestic VFX'
    Write-Host '  Q  Quit'
    Write-Host ''
    switch (Read-Answer '  Choose 1, 2, 3 or Q (Enter = 2)') {
        '' { $Mode = 'Fast' }
        '1' { $Mode = 'Standard' }
        '2' { $Mode = 'Fast' }
        '3' { $Uninstall = $true }
        default { Write-Host '  Nothing changed.'; Stop-WithPause 0 }
    }
}

$settings = Get-SettingsDir
$plugins = Join-Path $settings 'Plug-ins'
$helpers = Join-Path $settings 'helpers'
$presets = Get-PresetsDir
$panelDir = Join-Path $settings 'Scripts\ScriptUI Panels\Majestic VFX'
$scriptDir = Join-Path $settings 'Scripts\Majestic VFX'

Write-Host ''
# (Only for EffectCraft's own folders: a -ConfigDir install is somewhere the app isn't using.)
if (-not $ConfigDir -and (Test-EffectCraftRunning)) {
    Write-Host '  EffectCraft is open, so NOTHING WAS INSTALLED: Majestic VFX is still the version installed before.' -ForegroundColor Red
    Write-Host '  Close EffectCraft (File > Exit), then run this again. To have it done for you every time,'
    Write-Host '  start EffectCraft with "Start EffectCraft with Majestic VFX.cmd" (it updates Majestic VFX first).'
    Stop-WithPause 1
}
if (-not $ConfigDir) {
    $n = Stop-OrphanHelpers
    if ($n) { Write-Step "stopped $n Majestic VFX helper process(es) left running without EffectCraft" }
}

$helperInstalled = $false
try {
    if ($Uninstall) {
        Write-Host "  Removing Majestic VFX $Version"
        $w = Remove-Wasm $plugins
        $h = Remove-Helpers $helpers @($HelperExe, $TimeExe)
        $p = Remove-Presets $presets
        $s = Remove-Panels
        Write-Step "$w plug-ins removed from $plugins"
        Write-Step $(if ($h) { "helper removed from $helpers" } else { 'no helper installed' })
        Write-Step "$p presets removed from $presets"
        Write-Step $(if ($s) { "M_EaseGraph panel removed (your saved curves stay in EffectCraft's script settings)" } else { 'no panel installed' })
        if ([Environment]::GetEnvironmentVariable('EFFECTCRAFT_HELPERS', $EnvScope)) {
            if (Get-OtherHelpers $helpers) {
                Write-Step 'EFFECTCRAFT_HELPERS stays set: other helpers are installed.'
            } else {
                [Environment]::SetEnvironmentVariable('EFFECTCRAFT_HELPERS', $null, $EnvScope)
                Write-Step "EFFECTCRAFT_HELPERS removed ($EnvScope): no helpers are left"
            }
        }
        Write-Host '  Done. Restart EffectCraft.' -ForegroundColor Green
        Stop-WithPause 0
    }

    if ($Mode -eq 'Standard') {
        $src = Find-Payload 'MajesticVFX'
        if (-not $src) { throw 'the Majestic VFX plug-ins (.wasm) are not next to this installer; run .\build.ps1 first' }
        $missing = @($Effects | Where-Object { -not (Test-Path (Join-Path $src "$_.wasm")) })
        if ($missing.Count) { throw "the package is missing $($missing -join ', ')" }
        Write-Host "  Installing Majestic VFX $Version (Standard: WebAssembly plug-ins + helper)"
        New-Item -ItemType Directory -Force $plugins | Out-Null
        if (Remove-Helpers $helpers @($HelperExe)) { Write-Step "removed the older or Fast helper from $helpers" }
        $old = Remove-Wasm $plugins
        foreach ($e in $Effects) { Copy-Item (Join-Path $src "$e.wasm") $plugins -Force }
        $note = if ($old) { " (replaced $old)" } else { '' }
        Write-Step "$($Effects.Count) effect plug-ins -> $plugins$note"
        if ($NoHelper) {
            if (Remove-IfThere (Join-Path $helpers $TimeExe)) { Write-Step "removed the helper from $helpers" }
            Write-Step "$TimeEffects skipped (-NoHelper)"
        } else {
            $exe = Find-Payload "MajesticVFX-Helper\$HelperExe"
            if (-not $exe) { throw "$HelperExe is not next to this installer; run .\build.ps1 first" }
            New-Item -ItemType Directory -Force $helpers | Out-Null
            Copy-Item $exe (Join-Path $helpers $TimeExe) -Force
            Write-Step "$TimeEffects (helper) -> $helpers\$TimeExe"
            $helperInstalled = $true
        }
    } else {
        $src = Find-Payload "MajesticVFX-Helper\$HelperExe"
        if (-not $src) { throw "$HelperExe is not next to this installer; run .\build.ps1 first" }
        Write-Host "  Installing Majestic VFX $Version (Fast: native helper)"
        New-Item -ItemType Directory -Force $helpers | Out-Null
        $old = Remove-Wasm $plugins
        if ($old) { Write-Step "removed $old WebAssembly plug-ins from $plugins (same effects)" }
        if (Remove-Helpers $helpers @($TimeExe)) { Write-Step 'removed the Standard helper (the Fast helper has those effects too)' }
        Copy-Item $src $helpers -Force
        Write-Step "helper (all 78 effects) -> $helpers"
        $helperInstalled = $true
    }
    if ($helperInstalled) {
        if ($NoAutoStart) {
            if (-not [Environment]::GetEnvironmentVariable('EFFECTCRAFT_HELPERS', $EnvScope)) {
                $what = if ($Mode -eq 'Fast') { 'Majestic VFX' } else { $TimeEffects }
                Write-Step "In EffectCraft, choose Effect > Scan for Effect Helpers once per session to start $what."
            }
        } elseif ([Environment]::GetEnvironmentVariable('EFFECTCRAFT_HELPERS', $EnvScope) -eq '1') {
            Write-Step 'EFFECTCRAFT_HELPERS=1 is already set: EffectCraft starts the helper when it opens'
        } else {
            [Environment]::SetEnvironmentVariable('EFFECTCRAFT_HELPERS', '1', $EnvScope)
            Write-Step "EFFECTCRAFT_HELPERS=1 set ($EnvScope): EffectCraft starts the helper when it opens"
        }
    }
    if ($NoPresets) { Write-Step 'presets skipped (-NoPresets)' } else { Install-Presets $presets }
    if ($NoPanel) {
        if (Remove-Panels) { Write-Step "removed the M_EaseGraph panel (-NoPanel)" } else { Write-Step 'M_EaseGraph panel skipped (-NoPanel)' }
    } else { Install-Panels }
    # What is installed now, for the table.
    $installed = @($Similar.Keys | Where-Object {
            -not ($Mode -eq 'Standard' -and $NoHelper -and $HelperOnly -contains $_) -and
            -not ($NoPanel -and $_ -eq 'M_EaseGraph') })
    Show-Effects $installed
    Write-Host ''
    Write-Host '  Done. Start (or restart) EffectCraft: the effects are under Majestic VFX in Effects & Presets,' -ForegroundColor Green
    Write-Host '  the presets under * Animation Presets, the curve editor in Window > Majestic VFX > M_EaseGraph.jsx' -ForegroundColor Green
    Write-Host '  or File > Scripts > Majestic VFX > M_EaseGraph.jsx (give it a key in Edit > Keyboard Shortcuts).' -ForegroundColor Green
    if ($Launch) {
        $exe = Find-EffectCraft
        if ($exe) {
            Write-Host "  Starting EffectCraft with Majestic VFX $Version ..." -ForegroundColor Green
            Start-Process -FilePath $exe
            exit 0
        }
        Write-Host '  EffectCraft was not found where it installs; start it yourself.' -ForegroundColor Yellow
    }
    Stop-WithPause 0
} catch {
    Write-Host "  Failed: $($_.Exception.Message)" -ForegroundColor Red
    Stop-WithPause 1
}
