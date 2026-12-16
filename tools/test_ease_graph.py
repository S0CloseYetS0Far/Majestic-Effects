"""Tests the M_EaseGraph panel (panels/M_EaseGraph.jsx) in EffectCraft, headless.

    python tools/test_ease_graph.py

1. The maths and keyframe tests in panels/M_EaseGraph.tests.jsx (`effectcraft-cli script`).
2. The panel's UI, driven as a user would through EffectCraft's scriptui commands (the ones its
   UI sends): drag a handle (Shift onto the nearer line), type a curve, Reverse, the yellow
   Apply, My curves (only what you saved: click, double-click, one-click apply), Read Keys and
   reading on open, Live, Save / Rename / Delete with app.settings and a resize.
   (tools/test_ease_graph_gui.py tests it docked in the desktop app, with real mouse drags.)

Everything runs in a temporary settings folder (EFFECTCRAFT_CONFIG_DIR), never the user's. The
CLI is EFFECTCRAFT_CLI, else EffectCraft's usual install places. Exits 1 on any failure.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PANEL = os.path.join(ROOT, 'panels', 'M_EaseGraph.jsx')
TESTS = os.path.join(ROOT, 'panels', 'M_EaseGraph.tests.jsx')


def find_cli():
    cands = [os.environ.get('EFFECTCRAFT_CLI', '')]
    for base in (os.environ.get('LOCALAPPDATA', ''), os.environ.get('ProgramFiles', '')):
        if base:
            cands += [os.path.join(base, 'ArtCraft', 'EffectCraft', 'effectcraft-cli.exe'),
                      os.path.join(base, 'EffectCraft', 'effectcraft-cli.exe')]
    for c in cands:
        if c and os.path.isfile(c):
            return c
    sys.exit('effectcraft-cli.exe not found: set EFFECTCRAFT_CLI')


CLI = find_cli()
CFG = tempfile.mkdtemp(prefix='majestic-easegraph-')
ENV = dict(os.environ, EFFECTCRAFT_CONFIG_DIR=CFG)
failures = []


def check(name, ok, detail=''):
    print(('ok   ' if ok else 'FAIL ') + name + ('' if ok or not detail else ': ' + str(detail)))
    if not ok:
        failures.append(name)


def run(steps):
    f = os.path.join(CFG, 'steps.json')
    with open(f, 'w', encoding='utf-8') as h:
        json.dump(steps, h)
    r = subprocess.run([CLI, 'run', '--empty', '--commands', f, '--json'], capture_output=True,
                       text=True, encoding='utf-8', env=ENV)
    if r.returncode:
        sys.exit('CLI failed: ' + r.stderr[-2000:])
    return [s['result'] for s in json.loads(r.stdout)]


def script(code, name='check.jsx'):
    return {'command': 'script.run', 'params': {'code': code, 'name': name}}


def ui(cmd, **p):
    return {'command': 'scriptui.' + cmd, 'params': dict({'window': 'M_EaseGraph'}, **p)}


def widget(tree, name):
    if tree.get('name') == name:
        return tree
    for c in tree.get('children', []):
        w = widget(c, name)
        if w:
            return w
    return None


# ------------------------------------------------------------------ 1. maths and keyframes

r = subprocess.run([CLI, 'script', TESTS], capture_output=True, text=True, encoding='utf-8', env=ENV)
lines = (r.stdout + r.stderr).strip().splitlines()
bad = [l for l in lines if l.startswith('FAIL')]
for l in bad:
    print(l)
summary = lines[-1] if lines else '(no output)'
check('M_EaseGraph.tests.jsx: ' + summary, r.returncode == 0 and not bad and ' 0 failed' in summary)

# ------------------------------------------------------------------ 2. the UI

SETUP = script('''
var c = app.project.items.addComp("T", 640, 360, 1, 10, 30); c.openInViewer();
var l = c.layers.addSolid([1, 0, 0], "Box", 100, 100, 1);
var p = l.transform.rotation; p.setValueAtTime(0, 0); p.setValueAtTime(2, 100);''', 'setup.jsx')
SELECT = script('''var p = app.project.activeItem.layer(1).transform.rotation;
p.setSelectedAtKey(1, true); p.setSelectedAtKey(2, true);''', 'select.jsx')
with open(PANEL, encoding='utf-8') as h:
    OPEN = script(h.read(), 'M_EaseGraph.jsx')
EASES = script('''var c = app.project.activeItem, p = c.layer(1).transform.rotation;
var o = p.keyOutTemporalEase(1)[0], n = p.keyInTemporalEase(2)[0];
[o.influence, o.speed / 50, n.influence, n.speed / 50, p.keyOutInterpolationType(1) === KeyframeInterpolationType.LINEAR, p.valueAtTime(0.5, false)]''')
SETTINGS = {'command': 'script.settings.get', 'params': {'section': 'Majestic EaseGraph', 'key': 'presets'}}


def runl(steps):
    """Runs steps; a (label, step) pair's result is returned under its label."""
    plain = [s[1] if isinstance(s, tuple) else s for s in steps]
    res = run(plain)
    return {s[0]: r for s, r in zip(steps, res) if isinstance(s, tuple)}


def got(label, cmd='get', **p):
    return (label, ui(cmd, **p))


def text(r, name):
    return widget(r['root'], name)['text']


def fills(r, name='library'):
    return sum(1 for d in widget(r['root'], name).get('draw', []) if d['op'] == 'fill')


def eases(res):
    return res['result']


def near(a, b, tol):
    return all(abs(x - y) <= tol for x, y in zip(a, b))


def save_curve(bezier, name):
    return [ui('set', widget='bezier', value=bezier), ui('set', widget='name', value=name), ui('click', widget='save')]


# Opened with no keys selected; the keys are selected afterwards (as when you select them while
# the panel is open).
base = [SETUP, OPEN, SELECT]
R = runl(base + [got('t')])
tree = R['t']['root']
g = widget(tree, 'graph')
gx, gy, gw, gh = g['bounds']
check('the panel opens with the graph, My curves and buttons',
      all(widget(tree, n) for n in ('graph', 'library', 'bezier', 'apply', 'read', 'save', 'live', 'empty'))
      and not widget(tree, 'filter'), [c.get('name') for c in tree['children']])
check('it starts on Easy Ease', text(R['t'], 'bezier') == '0.333, 0, 0.667, 1', text(R['t'], 'bezier'))
check('the library is empty: no built-in curves', fills(R['t']) == 0, fills(R['t']))
check('and says how to fill it', 'Save' in text(R['t'], 'empty'), text(R['t'], 'empty'))
ap = widget(tree, 'apply')
yellow = [d for d in ap.get('draw', []) if d['op'] == 'fill']
check('Apply is drawn yellow, its label on it',
      bool(yellow) and near(yellow[0]['color'], [0.88, 0.74, 0.25, 1], 1e-6)
      and any(d['op'] == 'text' and d['text'] == 'Apply' for d in ap['draw']), ap.get('draw'))


def px(x, v, lo=-0.15, hi=1.15):
    """Graph pixel of normalised (x, v), as the panel maps it (margin 16)."""
    return 16 + (gw - 32) * x, gh - 16 - (gh - 32) * (v - lo) / (hi - lo)


def drag_steps(a, b, **mods):
    (x0, y0), (x1, y1) = px(*a), px(*b)
    steps = [ui('mouse', widget='graph', type='mousedown', x=x0, y=y0, button=0, buttons=1),
             ui('mouse', widget='graph', type='mousemove', x=(x0 + x1) / 2, y=(y0 + y1) / 2, buttons=1),
             ui('mouse', widget='graph', type='mousemove', x=x1, y=y1, buttons=1),
             ui('mouse', widget='graph', type='mouseup', x=x1, y=y1, button=0, buttons=0)]
    return [dict(s, params=dict(s['params'], **mods)) for s in steps]


# Drag the out handle from (0.333, 0) to (0.6, 0.2), then Apply.
drag = drag_steps((0.333, 0), (0.6, 0.2))
R = runl(base + drag + [got('t'), ui('click', widget='apply'), ('e', EASES), got('after')])
check('dragging the out handle moves it', text(R['t'], 'bezier') == '0.6, 0.2, 0.667, 1', text(R['t'], 'bezier'))
check('Apply eases the keys with the dragged curve', near(eases(R['e'])[:4], [60, 0.2 / 0.6, 33.3, 0], 0.05), eases(R['e']))
check('and says so', 'Eased 2 keyframe(s) (In-Out)' in text(R['after'], 'status'), text(R['after'], 'status'))

# Shift flattens a handle onto the nearer line: the bottom (0) or the top (1), for either handle.
R = runl(base + drag_steps((0.333, 0), (0.6, 0.2), shiftKey=True) + [got('low')])
check('Shift near the bottom: the out handle on the bottom line', text(R['low'], 'bezier') == '0.6, 0, 0.667, 1', text(R['low'], 'bezier'))
R = runl(base + drag_steps((0.333, 0), (0.6, 0.8), shiftKey=True) + [got('high')])
check('Shift near the top: the out handle on the top line', text(R['high'], 'bezier') == '0.6, 1, 0.667, 1', text(R['high'], 'bezier'))
R = runl(base + drag_steps((0.667, 1), (0.5, 0.25), shiftKey=True) + [got('in')])
check('Shift near the bottom: the in handle on the bottom line', text(R['in'], 'bezier') == '0.333, 0, 0.5, 0', text(R['in'], 'bezier'))
R = runl(base + drag_steps((0.667, 1), (0.5, 0.75), shiftKey=True) + [got('in1')])
check('Shift near the top: the in handle on the top line', text(R['in1'], 'bezier') == '0.333, 0, 0.5, 1', text(R['in1'], 'bezier'))
R = runl(base + drag_steps((0.333, 0), (0.6, 0.2), shiftKey=True, ctrlKey=True) + [got('m')])
check('Shift + Ctrl: flat, and the other handle mirrored', text(R['m'], 'bezier') == '0.6, 0, 0.4, 1', text(R['m'], 'bezier'))

# Pressing away from the handles drags nothing.
R = runl(base + [ui('mouse', widget='graph', type='mousedown', x=gw / 2, y=8, button=0, buttons=1),
                 ui('mouse', widget='graph', type='mousemove', x=gw / 2 + 40, y=30, buttons=1),
                 ui('mouse', widget='graph', type='mouseup', x=gw / 2 + 40, y=30), got('t')])
check('a press away from the handles changes nothing', text(R['t'], 'bezier') == '0.333, 0, 0.667, 1')

# Typing / pasting a curve, Reverse, Linear.
R = runl(base + [ui('set', widget='bezier', value='cubic-bezier(.1,.9,.2,1)'), got('pasted'),
                 ui('click', widget='reverse'), got('rev'),
                 ui('set', widget='bezier', value='nonsense'), got('bad'),
                 ui('click', widget='linear'), ui('click', widget='apply'), ('e', EASES)])
check('a pasted cubic-bezier is taken', text(R['pasted'], 'bezier') == '0.1, 0.9, 0.2, 1')
check('the readout shows the Keyframe Velocity terms', text(R['pasted'], 'readout').startswith('Out 10% × 9'), text(R['pasted'], 'readout'))
check('Reverse swaps the sides', text(R['rev'], 'bezier') == '0.8, 0, 0.9, 0.1', text(R['rev'], 'bezier'))
check('nonsense is refused, the curve kept', text(R['bad'], 'bezier') == '0.8, 0, 0.9, 0.1' and 'four numbers' in text(R['bad'], 'status'))
check('Linear applies Linear interpolation', eases(R['e'])[4] is True and abs(eases(R['e'])[5] - 25) < 0.01, eases(R['e']))

# My curves: what you save is all it holds; click loads, double-click applies.
CELL = 48  # cell + gap
MINE = save_curve('0.5, 0, 0.5, 1', 'Ease 50') + save_curve('0.333, 1.567, 0.667, 1', 'Back Out') + [ui('click', widget='linear')]
R = runl(base + MINE + [got('t'), ('e0', EASES),
                        ui('mouse', widget='library', type='click', x=CELL + 20, y=20, detail=1), got('loaded'), ('e1', EASES),
                        ui('mouse', widget='library', type='click', x=CELL + 20, y=20, detail=2), ('e2', EASES)])
check('saved curves show, and only they', fills(R['t']) == 2 and text(R['t'], 'empty') == '', fills(R['t']))
check('a click loads one, the keys untouched', text(R['loaded'], 'bezier') == '0.333, 1.567, 0.667, 1'
      and text(R['loaded'], 'name') == 'Back Out' and eases(R['e1']) == eases(R['e0']), (text(R['loaded'], 'bezier'), eases(R['e1'])))
check('a double-click applies it (overshoot)', near(eases(R['e2'])[:4], [33.3, 1.567 / 0.333, 33.3, 0], 0.05), eases(R['e2']))

# One-click apply, and Read Keys.
R = runl(base + MINE + [ui('click', widget='clickApplies'),
                        ui('mouse', widget='library', type='click', x=20, y=20, detail=1), ('e', EASES),
                        ui('click', widget='linear'), ui('click', widget='read'), got('read')])
check('with "Apply with one click" a click applies', near(eases(R['e'])[:4], [50, 0, 50, 0], 0.05), eases(R['e']))
check('Read Keys reads the curve back', text(R['read'], 'bezier') == '0.5, 0, 0.5, 1', text(R['read'], 'bezier'))

# Opened with eased keys selected, the panel shows their curve at once.
EASE_KEYS = script('''var p = app.project.activeItem.layer(1).transform.rotation;
p.setTemporalEaseAtKey(1, [new KeyframeEase(0, 50)], [new KeyframeEase(0, 50)]);
p.setTemporalEaseAtKey(2, [new KeyframeEase(0, 50)], [new KeyframeEase(0, 50)]);''', 'ease.jsx')
R = runl([SETUP, SELECT, EASE_KEYS, OPEN, got('t')])
check('opened with eased keys selected, it shows their curve', text(R['t'], 'bezier') == '0.5, 0, 0.5, 1'
      and 'selected keyframes' in text(R['t'], 'status'), (text(R['t'], 'bezier'), text(R['t'], 'status')))

# Run again while open (its File > Scripts key pressed again): no second window; the open one
# reads the keys at its next check (a scheduled task).
LIST = {'command': 'scriptui.list', 'params': {}}
RUN_TASKS = {'command': 'script.runTasks', 'params': {}}
WAIT = script('var t0 = Date.now(); while (Date.now() - t0 < 300) {}', 'wait.jsx')  # past the 200 ms check
R = runl([SETUP, OPEN, SELECT, EASE_KEYS, got('before'), OPEN, ('wins', LIST), WAIT, RUN_TASKS, got('after')])
check('run again while open: no second window', len(R['wins']) == 1, R['wins'])
check('the open one reads the selected keys', text(R['before'], 'bezier') == '0.333, 0, 0.667, 1'
      and text(R['after'], 'bezier') == '0.5, 0, 0.5, 1', (text(R['before'], 'bezier'), text(R['after'], 'bezier')))

# Live: the keys follow every change.
R = runl(base + [ui('click', widget='live')] + drag + [('e', EASES)])
check('Live applies after a drag', near(eases(R['e'])[:2], [60, 0.2 / 0.6], 0.05), eases(R['e']))

# Save, Rename, Delete, kept with app.settings. (The CLI keeps no settings between its runs, so
# "the next launch" is the panel closed and opened again in the same session.)
REOPEN = [ui('close'), OPEN]
R = runl(base + save_curve('0.2, 0.1, 0.3, 1', 'My Pop') + [('s1', SETTINGS), got('saved')]
         + REOPEN + [ui('mouse', widget='library', type='click', x=20, y=20, detail=1), got('reopened'),
                     ui('set', widget='name', value='Pop 2'), ui('click', widget='rename'), ('s2', SETTINGS),
                     ui('set', widget='bezier', value='0.25, 0.1, 0.3, 1'), ui('click', widget='save'), ('s3', SETTINGS), got('updated'),
                     ui('click', widget='delete'), ('s4', SETTINGS), got('deleted')])
doc = json.loads(R['s1']['value'])
check('Save keeps the curve in app.settings', doc['presets'] == [{'name': 'My Pop', 'bezier': [0.2, 0.1, 0.3, 1]}], doc)
check('it shows in My curves', fills(R['saved']) == 1)
t = R['reopened']
check('opened again, the panel has it', text(t, 'bezier') == '0.2, 0.1, 0.3, 1' and text(t, 'name') == 'My Pop', text(t, 'bezier'))
check('Rename', json.loads(R['s2']['value'])['presets'][0]['name'] == 'Pop 2', R['s2'])
check('Save under the same name updates it', json.loads(R['s3']['value'])['presets'] == [{'name': 'Pop 2', 'bezier': [0.25, 0.1, 0.3, 1]}]
      and 'Updated' in text(R['updated'], 'status'), (R['s3'], text(R['updated'], 'status')))
check('Delete', json.loads(R['s4']['value'])['presets'] == [] and fills(R['deleted']) == 0 and text(R['deleted'], 'empty') != '', R['s4'])

# A narrower panel lays My curves out in more rows.
SIX = sum((save_curve('0.%d, 0, 0.5, 1' % (i + 1), 'C%d' % i) for i in range(6)), [])
R = runl(base + SIX + [ui('resize', size=[200, 900]), got('t')])
lib = widget(R['t']['root'], 'library')
xs = [d['path'][0]['x'] for d in lib['draw'] if d['op'] == 'fill']
check('a resize re-flows My curves', len(xs) == 6 and max(xs) < 200 and lib['bounds'][3] >= 2 * CELL, (lib['bounds'], xs))

shutil.rmtree(CFG, ignore_errors=True)
print('M_EaseGraph UI tests: %s' % ('all passed' if not failures else '%d failed' % len(failures)))
sys.exit(1 if failures else 0)
