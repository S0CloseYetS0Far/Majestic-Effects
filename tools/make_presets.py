"""Make the Majestic VFX animation presets (.ecpreset) with the installed EffectCraft.

Each preset is built on a 1920 x 1080 composition (effects, values, keyframes), copied onto a
second layer (which leaves the pasted effects selected) and saved with `anim.savePreset`, so the
files are exactly what EffectCraft itself writes. Run after .\\build.ps1:

    python tools\\make_presets.py

The presets land in dist\\MajesticVFX-Presets. Key times are relative: a preset starts at the
current time where it's applied. Points (centres, light positions) are in pixels of a
1920 x 1080 layer.
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DIST = os.path.join(ROOT, 'dist', 'MajesticVFX').replace('\\', '/')
OUT = os.path.join(ROOT, 'dist', 'MajesticVFX-Presets')
# EffectCraft installs per user (LOCALAPPDATA) or for everyone (Program Files); EFFECTCRAFT_CLI
# names another one.
_CANDIDATES = [os.environ.get('EFFECTCRAFT_CLI', ''),
               os.path.join(os.environ.get('LOCALAPPDATA', ''), 'Programs', 'ArtCraft', 'EffectCraft', 'effectcraft-cli.exe'),
               os.path.join(os.environ.get('ProgramFiles', r'C:\Program Files'), 'ArtCraft', 'EffectCraft', 'effectcraft-cli.exe')]
CLI = next((c for c in _CANDIDATES if c and os.path.isfile(c)), _CANDIDATES[1])

ORANGE = [1.0, 0.55, 0.15, 1.0]

# name: [(effect, {param: value}, {param: [(seconds, value), ...]})]
PRESETS = {
    # ---- transitions out (0 -> 100 %) and in (100 -> 0 %)
    'Burn Away': [('M_NoiseReveal', {'stretch': 100, 'biasAmount': 50, 'edgeStyle': 2, 'size': 120, 'edgeWidth': 8, 'edgeColor': ORANGE}, {'progress': [(0, 0), (1.5, 100)]})],
    'Burn In': [('M_NoiseReveal', {'stretch': 100, 'biasAmount': 50, 'edgeStyle': 2, 'size': 120, 'edgeWidth': 8, 'edgeColor': ORANGE}, {'progress': [(0, 100), (1.5, 0)]})],
    'Magic Dissolve Out': [('M_NoiseReveal', {'stretch': 100, 'edgeStyle': 1, 'bias': 2, 'biasAmount': 40, 'edgeColor': [0.35, 0.75, 1.0, 1.0], 'edgeIntensity': 3, 'speed': 0.3}, {'progress': [(0, 0), (2, 100)]})],
    'Magic Dissolve In': [('M_NoiseReveal', {'stretch': 100, 'edgeStyle': 1, 'bias': 2, 'biasAmount': 40, 'edgeColor': [0.35, 0.75, 1.0, 1.0], 'edgeIntensity': 3, 'speed': 0.3}, {'progress': [(0, 100), (2, 0)]})],
    'Soft Dissolve Out': [('M_NoiseReveal', {'stretch': 100, 'edgeStyle': 0, 'bias': 0, 'size': 60, 'softness': 15}, {'progress': [(0, 0), (1, 100)]})],
    'Star Iris Out': [('M_ShapeReveal', {'edgeColor': [1, 1, 1, 1], 'shape': 5, 'count': 5, 'feather': 4, 'edgeWidth': 4}, {'progress': [(0, 0), (1, 100)]})],
    'Iris Close': [('M_ShapeReveal', {'shape': 2, 'reverse': 1, 'feather': 30}, {'progress': [(0, 0), (1, 100)]})],
    'Iris Open In': [('M_ShapeReveal', {'shape': 2, 'feather': 30}, {'progress': [(0, 100), (1, 0)]})],
    'Clock Wipe Out': [('M_ShapeReveal', {'shape': 1, 'direction': 0, 'feather': 10}, {'progress': [(0, 0), (1, 100)]})],
    'Soft Wipe Right': [('M_ShapeReveal', {'shape': 0, 'direction': 90, 'feather': 200}, {'progress': [(0, 0), (1, 100)]})],
    'Blinds In': [('M_ShapeReveal', {'shape': 6, 'count': 10, 'feather': 6}, {'progress': [(0, 100), (0.8, 0)]})],
    'Checkerboard Out': [('M_ShapeReveal', {'shape': 7, 'count': 12, 'feather': 2}, {'progress': [(0, 0), (1, 100)]})],
    'Tiles Fall Away': [('M_TileScatter', {'slow': 0, 'style': 2, 'columns': 16, 'order': 0, 'randomness': 40, 'rotation': 60}, {'progress': [(0, 0), (1.5, 100)]})],
    'Tiles Flip In': [('M_TileScatter', {'slow': 0, 'style': 3, 'columns': 10, 'duration': 50}, {'progress': [(0, 100), (1.2, 0)]})],
    'Tiles Shrink Out': [('M_TileScatter', {'slow': 0, 'style': 0, 'columns': 20, 'order': 1, 'rotation': 0}, {'progress': [(0, 0), (1, 100)]})],
    'Shatter Out': [('M_TileScatter', {'slow': 0, 'style': 4, 'columns': 24, 'order': 2, 'randomness': 60, 'duration': 25, 'rotation': 180}, {'progress': [(0, 0), (1.2, 100)]})],
    'Flash Out': [('M_BlowoutFade', {'style': 0}, {'progress': [(0, 0), (1, 100)]})],
    'Flash In': [('M_BlowoutFade', {'style': 0}, {'progress': [(0, 100), (1, 0)]})],
    'Defocus Out': [('M_BlowoutFade', {'style': 1, 'blurRadius': 80, 'fadeStart': 40}, {'progress': [(0, 0), (1, 100)]})],
    'Defocus In': [('M_BlowoutFade', {'style': 1, 'blurRadius': 80, 'fadeStart': 40}, {'progress': [(0, 100), (1, 0)]})],
    # ---- looks and animated treatments
    'Glow Pulse': [('M_BloomGlow', {'radius': 80, 'threshold': 70}, {'intensity': [(0, 0.5), (0.5, 3), (1, 0.5)]})],
    'Neon Title': [('M_NeonEdges', {'colorFrom': 0, 'glow': 1.5, 'blend': 0, 'from': 1, 'width': 3, 'radius': 60, 'background': 0, 'color': [1.0, 0.2, 0.8, 1.0]}, {}), ('M_BloomGlow', {'intensity': 1.5, 'threshold': 30, 'radius': 120}, {})],
    'Old Film': [('M_EmulsionGrain', {'amount': 45, 'size': 1.6}, {}), ('M_LensVignette', {'amount': 60, 'falloff': 1}, {}), ('M_ChromaSplit', {'fringe': 4, 'edges': 1}, {})],
    'Glitch Hit': [('M_ChromaSplit', {'offsetDistance': 0, 'fringe': 0, 'edges': 1}, {'offsetDistance': [(0, 0), (0.1, 40), (0.2, 0), (0.3, 25), (0.45, 0)]})],
    'Zoom Punch In': [('M_SpeedBlur', {'type': 1, 'smear': 0, 'edges': 1}, {'zoom': [(0, 60), (0.4, 0)]})],
    'Heat Haze': [('M_NoiseWarp', {'complexity': 4, 'drift': 40, 'amount': 6, 'size': 40, 'speed': 1.5, 'edges': 1}, {})],
    'Dream Warp': [('M_NoiseWarp', {'complexity': 4, 'drift': 40, 'style': 1, 'amount': 30, 'size': 200, 'speed': 0.2, 'edges': 1}, {}), ('M_BloomGlow', {'threshold': 50, 'radius': 150, 'intensity': 1}, {})],
    'Light Sweep': [('M_CameraFlare', {'brightness': 80}, {'source': [(0, [-200, 300]), (2, [2100, 300])]})],
    'God Rays': [('M_LightRays', {'color': [1, 0.86, 0.62, 1], 'length': 70, 'intensity': 2.5, 'source': [960, 200]}, {})],
    'Sunset Gradient': [('M_ColorRamp', {'startColor': [0.12, 0.05, 0.3, 1], 'endColor': [1.0, 0.55, 0.2, 1], 'useMiddle': 1, 'middleColor': [0.85, 0.25, 0.45, 1], 'start': [960, 0], 'end': [960, 1080]}, {})],
    'Smoke Background': [('M_PatternMaker', {'pattern': 0, 'size': 400, 'detail': 6, 'speed': 0.05, 'lowColor': [0, 0, 0, 1], 'highColor': [0.55, 0.6, 0.7, 1]}, {})],
    'Marble Background': [('M_PatternMaker', {'pattern': 3, 'size': 500, 'lowColor': [0.15, 0.15, 0.17, 1], 'highColor': [0.92, 0.9, 0.86, 1]}, {})],
    # 1.17.0
    'Swish 3D Out': [('M_MotionTransition', {'wrap': 0, 'style': 8}, {'progress': [(0, 0), (0.8, 100)]})],
    'Swish 3D In': [('M_MotionTransition', {'wrap': 0, 'style': 8}, {'progress': [(0, 100), (0.8, 0)]})],
    'Full Moon': [('M_Luna', {'color': [1, 0.97, 0.9, 1], 'haloSize': 400, 'atmos': 0, 'atmosSize': 200, 'atmosSpeed': 0.3, 'gamma': 1, 'fringe': 0, 'turbulence': 50, 'phase': 180, 'center': [1500, 260], 'size': 140, 'glow': 45, 'halo': 15}, {})],
    'Prism Reflections': [('M_PrismLens', {'mode': 1, 'sides': 6, 'size': 22, 'softness': 8, 'sizeFade': 12, 'opacityFade': 20, 'brightness': 150, 'source': [960, 540], 'zoom': 100, 'combine': 0, 'relWidth': 100, 'bothWays': 0, 'reflectionOpacity': 100, 'sourceRotate': 0, 'blurSource': 0, 'thresholdSoft': 10, 'wrap': 0, 'glow': 0, 'glowWidth': 5, 'gradient': 0, 'threshold': 55, 'copies': 4}, {})],
    'Laser Shot': [('M_LaserBeam', {'core': [1, 1, 0.85, 1], 'edge': [1, 0.15, 0.05, 1], 'fadeBack': 30, 'breakup': 0, 'length': 30}, {'position': [(0, -20), (0.5, 120)]})],
    'Soft Focus Glow': [('M_Blur', {'mode': 3, 'size': 40, 'softAmount': 45}, {})],
    'Diffuse Out': [('M_Dissolve', {'slowIn': 0, 'slowOut': 0, 'style': 16, 'amount': 120}, {'progress': [(0, 0), (1, 100)]})],
    'Starry Night': [('M_NightSky', {'streakCount': 4, 'streakMag': 0, 'combine': 2, 'altitude': 30, 'azimuth': 120}, {})],
    'Burnt Film': [('M_FilmDamage', {'flashes': 120, 'fade': 40, 'grain': 30, 'stains': 30, 'vignette': 40}, {})],
    'Iris Defocus Out': [('M_BlowoutFade', {'style': 3, 'blades': 6, 'blurRadius': 60}, {'progress': [(0, 0), (1, 100)]})],
    'Edge Spill Glow': [('M_GlowFX', {'mode': 5, 'threshold': 50, 'radius': 120}, {})],
}

# Presets of effects only the native helper has (made in a second run with the helper).
HELPER_PRESETS = {
    # On an adjustment layer, set Motion Source to the clip after applying it.
    'Smooth Motion Blur': [('M_FlowMotionBlur', {}, {})],
    'Slow Motion 50%': [('M_FlowRetime', {'speed': 50}, {})],
    'Speed Ramp': [('M_FlowRetime', {}, {'speed': [(0, 100), (0.5, 20), (1.5, 20), (2, 100)]})],
    # Glitches (M_GlitchJitter is helper only since 1.10.0; on footage or a precomp the Time
    # operator reads the other frames).
    'Glitch Jitter': [('M_GlitchJitter', {}, {})],
    'Glitch Burst': [('M_GlitchJitter', {'rate': 10}, {'amount': [(0, 0), (0.2, 100), (0.8, 100), (1, 0)]})],
    'Glitch Slide RGB': [('M_GlitchJitter', {'blur': 0, 'color': 0, 'light': 0, 'scale': 0, 'distance': 220, 'split': 100, 'rate': 6}, {})],
    'Glitch Punch': [('M_GlitchJitter', {'blur': 0, 'color': 0, 'slide': 0, 'scaleAmount': 30, 'lightMode': 1, 'exposure': 1, 'rate': 3}, {})],
    'Datamosh': [('M_TimeTools', {'moshBlock': 16, 'moshVary': 0, 'mode': 7, 'moshEvery': 48}, {})],
    'Glitch Time Skip': [('M_GlitchJitter', {'blur': 0, 'color': 0, 'light': 0, 'scale': 0, 'slide': 0, 'time': 1, 'timeMax': 8, 'rate': 4}, {})],
}
# M_Looks looks (helper only). Their files are named after the look itself ("M_Desert Gold"),
# without the "Majestic VFX - " prefix; install.ps1 lists these names ($LookPresets) so it can
# remove exactly them. Points are pixels of a 1920 x 1080 layer.
def look(values):
    return [('M_Looks', values, {})]


LOOK_PRESETS = {
    'M_Desert Gold': look({
        'tempOn': 1, 'tempWarmth': 45,
        'lggOn': 1, 'gainHue': 40, 'gainAmount': 35, 'liftHue': 30, 'liftAmount': 15, 'liftLevel': 3,
        'filmOn': 1, 'filmContrast': 1.3, 'filmToe': 10, 'filmWhite': 2.5,
        'mistOn': 1, 'mistThreshold': 75, 'mistGlow': 30, 'mistHaze': 10,
        'hsOn': 1, 'hsSat': 110,
        'grainOn': 1, 'grainAmount': 15,
        'vigOn': 1, 'vigAmount': 25,
    }),
    'M_Night Teal': look({
        'expoOn': 1, 'expoStops': -0.5,
        'tempOn': 1, 'tempWarmth': -40,
        'halOn': 1, 'halAmount': 60,
        'filmOn': 1, 'filmContrast': 1.6, 'filmToe': 30,
        'lggOn': 1, 'liftHue': 190, 'liftAmount': 40, 'liftLevel': -2, 'gammaLevel': -10,
        'toOn': 1, 'toPush': 60,
        'grainOn': 1, 'grainAmount': 20,
        'vigOn': 1, 'vigAmount': 35,
    }),
    'M_Bleached Memory': look({
        'edgeOn': 1, 'edgeBlur': 0.5,
        'vigOn': 1, 'vigAmount': 30,
        'filmOn': 1, 'filmContrast': 1.5, 'filmWhite': 2,
        'grainOn': 1, 'grainAmount': 25,
        'hsOn': 1, 'hsSat': 55,
        'contOn': 1, 'contAmount': 130, 'contPivot': 45,
        'lggOn': 1, 'liftLevel': 6, 'gainLevel': 95,
        'curveOn': 1, 'curveM0': 6, 'curveM4': 94,
    }),
    'M_Warm 16mm': look({
        'mistOn': 1, 'mistGlow': 20,
        'tempOn': 1, 'tempWarmth': 25,
        'vigOn': 1, 'vigAmount': 45,
        'caOn': 1, 'caAmount': 2,
        'edgeOn': 1, 'edgeBlur': 0.8, 'edgeStart': 40,
        'halOn': 1, 'halAmount': 70,
        'filmOn': 1, 'filmContrast': 1.5, 'filmToe': 25,
        'grainOn': 1, 'grainAmount': 38, 'grainSize': 1.6, 'grainColor': 30,
        'lggOn': 1, 'liftHue': 30, 'liftAmount': 10,
    }),
    'M_Soft Mist': look({
        'mistOn': 1, 'mistThreshold': 62, 'mistSize': 5, 'mistGlow': 55, 'mistHaze': 22,
        'tempOn': 1, 'tempWarmth': 10,
        'contOn': 1, 'contAmount': 90,
        'lggOn': 1, 'liftLevel': 4,
    }),
    'M_Steel Blue': look({
        'tempOn': 1, 'tempWarmth': -50,
        'filmOn': 1, 'filmContrast': 1.5,
        'vigOn': 1, 'vigAmount': 30,
        'hsOn': 1, 'hsSat': 70,
        'contOn': 1, 'contAmount': 120,
        'lggOn': 1, 'gainHue': 210, 'gainAmount': 20,
    }),
    'M_Faded Polaroid': look({
        'tempOn': 1, 'tempWarmth': 15,
        'vigOn': 1, 'vigAmount': 35, 'vigRoundness': 80,
        'grainOn': 1, 'grainAmount': 20,
        'curveOn': 1, 'curveM0': 12, 'curveM1': 30, 'curveM3': 72, 'curveM4': 92,
        'lggOn': 1, 'liftHue': 150, 'liftAmount': 25, 'gainHue': 50, 'gainAmount': 25,
        'hsOn': 1, 'hsSat': 85,
    }),
    'M_Neon Noir': look({
        'expoOn': 1, 'expoStops': -0.7,
        'halOn': 1, 'halAmount': 100, 'halColor': [1.0, 0.2, 0.6, 1.0],
        'vigOn': 1, 'vigAmount': 50,
        'grainOn': 1, 'grainAmount': 15,
        'contOn': 1, 'contAmount': 150,
        'hsOn': 1, 'hsSat': 130,
        'rngOn': 1, 'rngHue': 300, 'rngSat': 140,
        'lggOn': 1, 'liftHue': 200, 'liftAmount': 30, 'gainHue': 320, 'gainAmount': 25,
    }),
    'M_Golden Hour': look({
        'spotOn': 1, 'spotCenter': [1350, 300], 'spotRadius': 45, 'spotFeather': 80, 'spotStops': 0.6,
        'mistOn': 1, 'mistThreshold': 75, 'mistGlow': 35,
        'gradOn': 1, 'gradDensity': 0.6, 'gradColor': [1.0, 0.75, 0.45, 1.0],
        'tempOn': 1, 'tempWarmth': 40,
        'vigOn': 1, 'vigAmount': 30,
        'toOn': 1, 'toPush': 30, 'toBalance': 30,
    }),
    'M_Clean Punch': look({
        'vigOn': 1, 'vigAmount': 15,
        'rollOn': 1, 'rollKnee': 75, 'rollWhite': 2,
        'contOn': 1, 'contAmount': 115,
        'hsOn': 1, 'hsSat': 115, 'hsVibrance': 25,
        'lggOn': 1, 'gainLevel': 103,
        'sharpOn': 1, 'sharpAmount': 50,
    }),
}
ALL = {**PRESETS, **HELPER_PRESETS, **LOOK_PRESETS}
HELPER = os.path.join(ROOT, 'dist', 'MajesticVFX-Helper', 'effectcraft-helper-majestic.exe')


def file_name(name):
    """A look keeps its own name; every other preset is "Majestic VFX - <name>"."""
    return name if name in LOOK_PRESETS else f'Majestic VFX - {name}'


def steps_for(name, effects):
    s = [
        {'command': 'comp.new', 'params': {'name': name, 'width': 1920, 'height': 1080, 'frameRate': 30, 'duration': 10}},
        {'command': 'layer.newSolid', 'params': {'color': '#7a7a7a', 'name': 'Build'}},
    ]
    for i, (fx, values, keys) in enumerate(effects, start=1):
        s.append({'command': 'effect.apply', 'params': {'layer': '#1', 'effect': fx}})
        for k, v in values.items():
            s.append({'command': 'prop.set', 'params': {'layer': '#1', 'path': f'effects/#{i}/{k}', 'value': v}})
        for k, ks in keys.items():
            for t, v in ks:
                s.append({'command': 'prop.addKey', 'params': {'layer': '#1', 'path': f'effects/#{i}/{k}', 'time': t, 'value': v}})
    s.append({'command': 'effect.copy', 'params': {'layer': '#1', 'effects': list(range(1, len(effects) + 1))}})
    s.append({'command': 'layer.newSolid', 'params': {'color': '#7a7a7a', 'name': 'Target'}})
    s.append({'command': 'effect.paste', 'params': {'layers': ['#1']}})
    path = os.path.join(OUT, f'{file_name(name)}.ecpreset').replace('\\', '/')
    s.append({'command': 'anim.savePreset', 'params': {'path': path, 'name': file_name(name)}})
    return s


def run(first, presets, env=None):
    steps = [first]
    for name, effects in presets.items():
        steps += steps_for(name, effects)
    with tempfile.NamedTemporaryFile('w', suffix='.json', delete=False, encoding='utf-8') as f:
        json.dump(steps, f)
        path = f.name
    try:
        r = subprocess.run([CLI, 'run', '--empty', '--commands', path, '--json'], capture_output=True, text=True, encoding='utf-8', env=env)
    finally:
        os.remove(path)
    if r.returncode != 0:
        print(r.stdout[-2000:], r.stderr[-2000:])
        sys.exit(1)


def main():
    os.makedirs(OUT, exist_ok=True)
    # An empty settings folder, so that an installed (older) pack isn't used instead of dist.
    with tempfile.TemporaryDirectory(prefix='majestic-presets-', ignore_cleanup_errors=True) as config:
        env = dict(os.environ, EFFECTCRAFT_CONFIG_DIR=config)
        run({'command': 'effect.plugins.load', 'params': {'folder': DIST}}, PRESETS, env)
        # The helper is found through EFFECTCRAFT_HELPER_PATH for this run only (nothing installed).
        env['EFFECTCRAFT_HELPER_PATH'] = HELPER
        run({'command': 'effect.helpers.scan', 'params': {}}, {**HELPER_PRESETS, **LOOK_PRESETS}, env)
    print(f'{len(ALL)} presets in {OUT}')


if __name__ == '__main__':
    main()
