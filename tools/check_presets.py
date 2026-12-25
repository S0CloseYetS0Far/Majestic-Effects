"""Check the Majestic VFX presets with the installed EffectCraft (nothing is installed).

Applies every dist\\MajesticVFX-Presets\\*.ecpreset to an adjustment layer over a grey solid with
white text (presets in ON_TEXT go on the text layer), saves a frame half way through its keys
to out\\presets\\<name>.png and prints any errors. With --helper it uses the native helper
(EFFECTCRAFT_HELPER_PATH for this run only), which is much faster; otherwise the plug-ins in
dist\\MajesticVFX are loaded for the session, with a temporary time-only copy of the helper for
M_FlowMotionBlur and M_FlowRetime (as the Standard install has).

    python tools\\check_presets.py [--helper] [--sheet]

--sheet also writes out\\presets\\_sheet.png, a contact sheet of all the frames (needs Pillow).
"""
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make_presets import ALL, CLI, DIST, HELPER, OUT, ROOT  # noqa: E402

FRAMES = os.path.join(ROOT, 'out', 'presets')
# Presets meant for the text layer itself (they work on its outline, or read its other
# frames, which an adjustment layer has none of); the rest go on an adjustment layer over the
# whole picture.
ON_TEXT = {'Neon Title', 'Smooth Motion Blur', 'Glitch Jitter', 'Glitch Burst', 'Glitch Slide RGB',
           'Slow Motion 50%', 'Speed Ramp'}


def mid_time(effects):
    times = [t for _, _, keys in effects for ks in keys.values() for t, _ in ks]
    return (max(times) / 2) if times else 0.5


def main():
    helper = '--helper' in sys.argv
    os.makedirs(FRAMES, exist_ok=True)
    files = sorted(glob.glob(os.path.join(OUT, '*.ecpreset')))
    if not files:
        sys.exit(f'no presets in {OUT}: run tools\\make_presets.py first')
    # Without --helper: the plug-ins, plus the helper under its time-only name (the Standard
    # install) for M_FlowMotionBlur and M_FlowRetime.
    steps = [{'command': 'effect.helpers.scan', 'params': {}}]
    if not helper:
        steps.insert(0, {'command': 'effect.plugins.load', 'params': {'folder': DIST}})
    names = []
    for f in files:
        name = os.path.basename(f)[:-len('.ecpreset')].removeprefix('Majestic VFX - ')
        names.append(name)
        steps += [
            {'command': 'comp.new', 'params': {'name': name, 'width': 1920, 'height': 1080, 'frameRate': 30, 'duration': 10, 'background': '#000000'}},
            {'command': 'layer.newSolid', 'params': {'color': '#7a7a7a'}},
            {'command': 'layer.newText', 'params': {'text': 'MAJESTIC', 'size': 300, 'fill': '#ffffff', 'position': [960, 640]}},
            {'command': 'layer.newAdjustment', 'params': {'name': 'Fx'}},
            {'command': 'anim.applyPreset', 'params': {'path': f.replace('\\', '/'), 'layers': ['#2' if name in ON_TEXT else '#1']}},
            {'command': 'comp.saveFrameAs', 'params': {'path': os.path.join(FRAMES, name + '.png').replace('\\', '/'), 'time': mid_time(ALL.get(name, [])), 'transparent': False}},
        ]
    with tempfile.NamedTemporaryFile('w', suffix='.json', delete=False, encoding='utf-8') as f:
        json.dump(steps, f)
        path = f.name
    time_dir = tempfile.mkdtemp(prefix='majestic-time-')
    # An empty settings folder, so that an installed (older) pack isn't used instead of dist.
    config = tempfile.mkdtemp(prefix='majestic-presets-')
    env = dict(os.environ, EFFECTCRAFT_CONFIG_DIR=config)
    if helper:
        env['EFFECTCRAFT_HELPER_PATH'] = HELPER
    else:
        shutil.copy(HELPER, os.path.join(time_dir, 'effectcraft-helper-majestic-time.exe'))
        env['EFFECTCRAFT_HELPER_PATH'] = time_dir
    try:
        r = subprocess.run([CLI, 'run', '--empty', '--commands', path, '--json'], capture_output=True, text=True, encoding='utf-8', env=env)
    finally:
        os.remove(path)
        shutil.rmtree(time_dir, ignore_errors=True)
        shutil.rmtree(config, ignore_errors=True)
    errors = re.findall(r'"error":"[^"]*"', r.stdout) + ([r.stderr.strip()] if r.returncode else [])
    missing = [n for n in names if not os.path.exists(os.path.join(FRAMES, n + '.png'))]
    print(f'{len(names)} presets applied, {len(missing)} frames missing, {len(errors)} errors')
    for e in errors[:20]:
        print('  ', e)
    if '--sheet' in sys.argv:
        sheet(names)
    sys.exit(1 if errors or missing else 0)


def sheet(names):
    from PIL import Image, ImageDraw
    cols, tw, th = 6, 320, 180
    rows = (len(names) + cols - 1) // cols
    img = Image.new('RGB', (cols * tw, rows * (th + 20)), (30, 30, 30))
    d = ImageDraw.Draw(img)
    for i, n in enumerate(names):
        p = os.path.join(FRAMES, n + '.png')
        if not os.path.exists(p):
            continue
        x, y = (i % cols) * tw, (i // cols) * (th + 20)
        img.paste(Image.open(p).convert('RGB').resize((tw, th)), (x, y))
        d.text((x + 4, y + th + 3), n, fill=(230, 230, 230))
    out = os.path.join(FRAMES, '_sheet.png')
    img.save(out)
    print('sheet:', out)


if __name__ == '__main__':
    main()
