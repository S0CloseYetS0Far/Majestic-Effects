# Builds the Majestic VFX effect plug-ins and puts them in dist\MajesticVFX, ready to install in
# EffectCraft (Effect > Install Effect Plug-in..., or effect.plugins.install {"folder": ...}).
#
#   .\build.ps1          build (release) and copy
#   .\build.ps1 -Test    run the unit and golden-image tests first
#   .\build.ps1 -Package also make dist\MajesticVFX-<version>-Windows (+ .zip): the plug-ins, the
#                        native helper, the presets, the M_EaseGraph panel and the one-step
#                        installer, ready to hand on
param([switch]$Test, [switch]$Package)

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# The WebAssembly target ships with rustup but has to be added once.
if (-not ((rustup target list --installed) -contains 'wasm32-unknown-unknown')) {
    rustup target add wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

$names = [ordered]@{
    'majestic_bloom_glow'   = 'M_BloomGlow'
    'majestic_chroma_split' = 'M_ChromaSplit'
    'majestic_light_rays'   = 'M_LightRays'
    'majestic_speed_blur'   = 'M_SpeedBlur'
    'majestic_noise_warp'   = 'M_NoiseWarp'
    'majestic_emulsion_grain' = 'M_EmulsionGrain'
    'majestic_lens_vignette' = 'M_LensVignette'
    'majestic_neon_edges'   = 'M_NeonEdges'
    'majestic_camera_flare' = 'M_CameraFlare'
    'majestic_color_ramp'   = 'M_ColorRamp'
    'majestic_pattern_maker' = 'M_PatternMaker'
    'majestic_shape_reveal' = 'M_ShapeReveal'
    'majestic_noise_reveal' = 'M_NoiseReveal'
    'majestic_tile_scatter' = 'M_TileScatter'
    'majestic_blowout_fade' = 'M_BlowoutFade'
    'majestic_color_tweak' = 'M_ColorTweak'
    'majestic_tone_map' = 'M_ToneMap'
    'majestic_lens_warp' = 'M_LensWarp'
    'majestic_kaleido' = 'M_Kaleido'
    'majestic_half_tone' = 'M_HalfTone'
    'majestic_mosaic' = 'M_Mosaic'
    'majestic_edge_style' = 'M_EdgeStyle'
    'majestic_shake' = 'M_Shake'
    'majestic_blur' = 'M_Blur'
    'majestic_sharpen' = 'M_Sharpen'
    'majestic_glint' = 'M_Glint'
    'majestic_glow_fx' = 'M_GlowFX'
    'majestic_film_damage' = 'M_FilmDamage'
    'majestic_video_damage' = 'M_VideoDamage'
    'majestic_pixel_sort' = 'M_PixelSort'
    'majestic_dissolve' = 'M_Dissolve'
    'majestic_wipe_shapes' = 'M_WipeShapes'
    'majestic_swish_pan' = 'M_SwishPan'
    'majestic_lightning' = 'M_Lightning'
    'majestic_sparkles' = 'M_Sparkles'
    'majestic_grid' = 'M_Grid'
    'majestic_light_leak' = 'M_LightLeak'
    'majestic_drop_shadow' = 'M_DropShadow'
    'majestic_paint_style' = 'M_PaintStyle'
    'majestic_textures' = 'M_Textures'
    'majestic_clouds_fx' = 'M_CloudsFX'
    'majestic_aurora' = 'M_Aurora'
    'majestic_scramble' = 'M_Scramble'
    'majestic_vintage_color' = 'M_VintageColor'
    'majestic_light_dissolve' = 'M_LightDissolve'
    'majestic_motion_transition' = 'M_MotionTransition'
    'majestic_defocus' = 'M_Defocus'
    'majestic_edge_blur' = 'M_EdgeBlur'
    'majestic_warp_tools' = 'M_WarpTools'
    'majestic_zebra' = 'M_Zebra'
    'majestic_lighting' = 'M_Lighting'
    'majestic_bokeh_lights' = 'M_BokehLights'
    'majestic_caustics' = 'M_Caustics'
    'majestic_dust' = 'M_Dust'
    'majestic_muzzle_flash' = 'M_MuzzleFlash'
    'majestic_shape' = 'M_Shape'
    'majestic_grunge' = 'M_Grunge'
    'majestic_matte_ops' = 'M_MatteOps'
    'majestic_luna' = 'M_Luna'
    'majestic_prism_lens' = 'M_PrismLens'
    'majestic_point_gradient' = 'M_PointGradient'
    'majestic_laser_beam' = 'M_LaserBeam'
    'majestic_night_sky' = 'M_NightSky'
    'majestic_color_space' = 'M_ColorSpace'
}
# M_FlowMotionBlur and M_FlowRetime have no plug-in: they read frames at any time and other
# layers' frames (for adjustment layers), which only the helper can ask for.
# M_Looks reads .cube files, which a plug-in can't either.
$helperOnly = [ordered]@{
    'majestic_flow_motion_blur' = 'M_FlowMotionBlur'
    'majestic_flow_retime'      = 'M_FlowRetime'
    'majestic_looks'            = 'M_Looks'
    # Its Time operator jumps several frames (since 1.10.0).
    'majestic_glitch_jitter'    = 'M_GlitchJitter'
    # Reads the layer at other times (since 1.12.0).
    'majestic_time_tools'       = 'M_TimeTools'
    'majestic_deflicker' = 'M_Deflicker'
    'majestic_feedback' = 'M_Feedback'
    'majestic_edit_tools' = 'M_EditTools'
    # Read another layer, the parameters at other times, other frames, or .cube files (1.17.0).
    'majestic_layer_mix' = 'M_LayerMix'
    'majestic_lut_stack' = 'M_LutStack'
    'majestic_mo_curves' = 'M_MoCurves'
    'majestic_clean_plate' = 'M_CleanPlate'
    # Reads a depth-map layer (1.18.0).
    'majestic_depth_fx' = 'M_DepthFX'
    # Tracks the shot's motion across frames (1.20.0).
    'majestic_tracked_whip' = 'M_TrackedWhip'
}

# Everything the pack has must reach Install Majestic VFX.cmd (the user runs it to update): stop the
# build when an effect, panel or preset is missing from the installer, the helper or the package.
function Assert-Complete {
    $problems = @()
    $installer = Get-Content (Join-Path $PSScriptRoot 'install.ps1') -Raw
    $helperToml = Get-Content (Join-Path $PSScriptRoot 'helper\Cargo.toml') -Raw
    $helperMain = Get-Content (Join-Path $PSScriptRoot 'helper\src\main.rs') -Raw
    foreach ($dir in Get-ChildItem (Join-Path $PSScriptRoot 'effects') -Directory) {
        $crate = 'majestic_' + $dir.Name.Replace('-', '_')
        if (-not ($names.Contains($crate) -or $helperOnly.Contains($crate))) {
            $problems += "effects\$($dir.Name): add $crate to build.ps1 (`$names for a plug-in, `$helperOnly for a helper-only effect)"
        }
        if ($helperToml -notmatch [regex]::Escape("../effects/$($dir.Name)")) { $problems += "effects\$($dir.Name) is not a dependency of helper\Cargo.toml" }
        if ($helperMain -notmatch "\b$crate\b") { $problems += "$crate is not served by helper\src\main.rs" }
    }
    # The installer's plug-in list is exactly the plug-ins built here.
    $m = [regex]::Match($installer, '\$Effects = @\(([^)]*)\)')
    $listed = @([regex]::Matches($m.Groups[1].Value, "'([^']+)'") | ForEach-Object { $_.Groups[1].Value })
    foreach ($n in $names.Values) { if ($listed -notcontains $n) { $problems += "$n is not in install.ps1's `$Effects" } }
    foreach ($n in $listed) { if (@($names.Values) -notcontains $n) { $problems += "install.ps1's `$Effects lists $n, which is not built" } }
    # Every panel (not its tests) is installed.
    $m = [regex]::Match($installer, '\$Panels = @\(([^)]*)\)')
    $panelList = @([regex]::Matches($m.Groups[1].Value, "'([^']+)'") | ForEach-Object { $_.Groups[1].Value })
    foreach ($p in Get-ChildItem (Join-Path $PSScriptRoot 'panels') -Filter *.jsx | Where-Object { $_.Name -notlike '*.tests.jsx' }) {
        if ($panelList -notcontains $p.Name) { $problems += "panels\$($p.Name) is not in install.ps1's `$Panels" }
    }
    # Every effect and panel has its row in the installer's table ($Similar), and the helper-only
    # ones are in its $HelperOnly.
    $m = [regex]::Match($installer, '(?s)\$Similar = \[ordered\]@\{(.*?)\n\}')
    $rows = @([regex]::Matches($m.Groups[1].Value, "'(M_[A-Za-z0-9]+)'\s*=") | ForEach-Object { $_.Groups[1].Value })
    $panelNames = @($panelList | ForEach-Object { $_ -replace '\.jsx$', '' })
    foreach ($n in @($names.Values) + @($helperOnly.Values) + $panelNames) {
        if ($rows -notcontains $n) { $problems += "$n has no row in install.ps1's `$Similar table" }
    }
    $m = [regex]::Match($installer, '\$HelperOnly = @\(([^)]*)\)')
    $ho = @([regex]::Matches($m.Groups[1].Value, "'([^']+)'") | ForEach-Object { $_.Groups[1].Value })
    foreach ($n in $helperOnly.Values) { if ($ho -notcontains $n) { $problems += "$n is not in install.ps1's `$HelperOnly" } }
    # The M_Looks looks of make_presets.py are the installer's $LookPresets.
    $m = [regex]::Match($installer, '(?s)\$LookPresets = @\((.*?)\)')
    $lp = @([regex]::Matches($m.Groups[1].Value, "'([^']+)'") | ForEach-Object { $_.Groups[1].Value })
    $looks = @(Get-PresetNames | Where-Object { $_ -like 'M_*' })
    foreach ($n in $looks) { if ($lp -notcontains $n) { $problems += "look preset $n is not in install.ps1's `$LookPresets" } }
    foreach ($n in $lp) { if ($looks -notcontains $n) { $problems += "install.ps1's `$LookPresets lists $n, which make_presets.py doesn't make" } }
    if ($problems.Count) {
        $problems | ForEach-Object { Write-Host "  MISSING: $_" -ForegroundColor Red }
        throw "the installer would leave things out (see above)"
    }
}

# The preset names tools\make_presets.py makes (its PRESETS, HELPER_PRESETS and LOOK_PRESETS
# tables). A look ("M_...") is saved as "<name>.ecpreset", the others as "Majestic VFX - <name>".
function Get-PresetNames {
    $src = Get-Content (Join-Path $PSScriptRoot 'tools\make_presets.py') -Raw
    $all = @()
    foreach ($t in [regex]::Matches($src, '(?s)\n[A-Z_]*PRESETS = \{(.*?)\n\}')) {
        $all += @([regex]::Matches($t.Groups[1].Value, "(?m)^    '([^']+)':") | ForEach-Object { $_.Groups[1].Value })
    }
    return $all
}

Assert-Complete

if ($Test) {
    cargo test
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    # The helper is its own workspace, with the protocol tests.
    cargo test --manifest-path helper\Cargo.toml
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

cargo build --release --target wasm32-unknown-unknown
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$out = Join-Path $PSScriptRoot 'dist\MajesticVFX'
New-Item -ItemType Directory -Force $out | Out-Null
# Only this version's plug-ins (an older build may have left others).
Get-ChildItem $out -Filter *.wasm | Remove-Item -Force
foreach ($crate in $names.Keys) {
    $from = Join-Path $PSScriptRoot "target\wasm32-unknown-unknown\release\$crate.wasm"
    Copy-Item $from (Join-Path $out "$($names[$crate]).wasm") -Force
}
# The native helper (a separate workspace: see helper\Cargo.toml).
# No build-machine paths in the published program: the user folder and this folder (which
# Rust keeps for panic messages) are rewritten. Encoded flags, as the paths can hold spaces.
$remap = @("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$PSScriptRoot=majestic")
if ($env:CARGO_HOME) { $remap = @("--remap-path-prefix=$env:CARGO_HOME=cargo") + $remap }
$env:CARGO_ENCODED_RUSTFLAGS = $remap -join [char]0x1f
cargo build --release --manifest-path helper\Cargo.toml
Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$helperOut = Join-Path $PSScriptRoot 'dist\MajesticVFX-Helper'
New-Item -ItemType Directory -Force $helperOut | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'helper\target\release\effectcraft-helper-majestic.exe') $helperOut -Force

Write-Host "Built into $out :"
Get-ChildItem $out -Filter *.wasm | ForEach-Object { Write-Host ("  {0,-20} {1,7:N0} bytes" -f $_.Name, $_.Length) }
Write-Host "Native helper: $helperOut\effectcraft-helper-majestic.exe"

if ($Package) {
    $version = (Select-String -Path (Join-Path $PSScriptRoot 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $installer = Get-Content (Join-Path $PSScriptRoot 'install.ps1') -Raw
    if ($installer -notmatch "\`$Version = '$([regex]::Escape($version))'") { throw "install.ps1's `$Version isn't $version" }
    $presets = Join-Path $PSScriptRoot 'dist\MajesticVFX-Presets'
    $want = Get-PresetNames
    $file = { param($n) if ($n -like 'M_*') { "$n.ecpreset" } else { "Majestic VFX - $n.ecpreset" } }
    # Missing, or older than the script that makes them.
    $script = (Get-Item (Join-Path $PSScriptRoot 'tools\make_presets.py')).LastWriteTime
    $missing = @($want | Where-Object { $f = Join-Path $presets (& $file $_); -not (Test-Path -LiteralPath $f) -or (Get-Item -LiteralPath $f).LastWriteTime -lt $script })
    if ($missing.Count) {
        # The presets are made with the installed EffectCraft (see tools\make_presets.py).
        Write-Host "Making the presets ($($missing.Count) missing or out of date: $($missing -join ', '))"
        python (Join-Path $PSScriptRoot 'tools\make_presets.py')
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    $still = @($want | Where-Object { -not (Test-Path -LiteralPath (Join-Path $presets (& $file $_))) })
    if ($still.Count) { throw "presets not made: $($still -join ', ')" }
    $pkg = Join-Path $PSScriptRoot "dist\MajesticVFX-$version-Windows"
    if (Test-Path $pkg) { Remove-Item $pkg -Recurse -Force }
    New-Item -ItemType Directory $pkg | Out-Null
    Copy-Item $out, $helperOut, $presets -Destination $pkg -Recurse
    # The ScriptUI panels (not their tests).
    $panels = Join-Path $pkg 'MajesticVFX-Panels'
    New-Item -ItemType Directory $panels | Out-Null
    Get-ChildItem 'panels' -Filter *.jsx | Where-Object { $_.Name -notlike '*.tests.jsx' } | Copy-Item -Destination $panels
    Copy-Item 'install.ps1', 'Install Majestic VFX.cmd', 'Uninstall Majestic VFX.cmd', 'Start EffectCraft with Majestic VFX.cmd', 'README.md', 'CHANGELOG.md', 'LICENSE-MIT', 'LICENSE-APACHE' -Destination $pkg
    # The full guide the README links to.
    Copy-Item 'docs' -Destination $pkg -Recurse
    Copy-Item 'tools\INSTALL.txt' (Join-Path $pkg 'READ ME FIRST.txt')
    # Every Sapphire effect and what covers it.
    python (Join-Path $PSScriptRoot 'tools\sapphire_coverage.py') (Join-Path $PSScriptRoot 'SAPPHIRE COVERAGE.md')
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Copy-Item (Join-Path $PSScriptRoot 'SAPPHIRE COVERAGE.md') $pkg
    $zip = "$pkg.zip"
    if (Test-Path $zip) { Remove-Item $zip -Force }
    Compress-Archive -Path (Join-Path $pkg '*') -DestinationPath $zip
    Write-Host "Package: $pkg"
    Write-Host "         $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB)"
    # Older packages go to the Recycle Bin: their installers would put an older Majestic VFX back.
    Add-Type -AssemblyName Microsoft.VisualBasic
    $dist = Join-Path $PSScriptRoot 'dist'
    foreach ($old in Get-ChildItem $dist | Where-Object { $_.Name -match '^MajesticVFX-(\d+\.\d+\.\d+)-Windows(\.zip)?$' -and $Matches[1] -ne $version }) {
        if ($old.PSIsContainer) {
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($old.FullName, 'OnlyErrorDialogs', 'SendToRecycleBin')
        } else {
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($old.FullName, 'OnlyErrorDialogs', 'SendToRecycleBin')
        }
        Write-Host "         (older $($old.Name) moved to the Recycle Bin)"
    }
}
