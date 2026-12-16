"""Tests the M_EaseGraph panel docked in the EffectCraft desktop app, with real mouse input.

    python tools/test_ease_graph_gui.py [--keep]

Starts effectcraft.exe on a temporary settings folder (EFFECTCRAFT_CONFIG_DIR; the user's own
settings, plug-ins and scripts are not touched) with the panel installed there as the installer
puts it (Scripts/ScriptUI Panels/Majestic VFX/M_EaseGraph.jsx and Scripts/Majestic VFX/M_EaseGraph.jsx), and
drives it over the control channel (docs/control-protocol.md in EffectCraft): a keyboard shortcut
given to File > Scripts > Majestic VFX > M_EaseGraph.jsx opens it floating on the selected keys' curve,
pointer drags of a handle (with Shift onto the nearer line), a click on the yellow Apply, the key
again (the open window reads the keys, no second one opens), Save and a double-click in My curves,
then the docked panel (Window > Majestic VFX) answering the key. Screenshots go to
out/easegraph/. The app is closed at the end (--keep leaves it open).
"""
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PANEL = os.path.join(ROOT, 'panels', 'M_EaseGraph.jsx')
OUT = os.path.join(ROOT, 'out', 'easegraph')
PORT = 9871


def find_app():
    cands = [os.environ.get('EFFECTCRAFT_APP', '')]
    for base in (os.environ.get('LOCALAPPDATA', ''), os.environ.get('ProgramFiles', '')):
        if base:
            cands += [os.path.join(base, 'ArtCraft', 'EffectCraft', 'effectcraft.exe'),
                      os.path.join(base, 'EffectCraft', 'effectcraft.exe')]
    for c in cands:
        if c and os.path.isfile(c):
            return c
    sys.exit('effectcraft.exe not found: set EFFECTCRAFT_APP')


failures = []


def check(name, ok, detail=''):
    print(('ok   ' if ok else 'FAIL ') + name + ('' if ok or not detail else ': ' + str(detail)))
    if not ok:
        failures.append(name)


class Control:
    def __init__(self, port):
        deadline = time.time() + 60
        while True:
            try:
                self.s = socket.create_connection(('127.0.0.1', port), timeout=70)
                break
            except OSError:
                if time.time() > deadline:
                    raise
                time.sleep(0.5)
        self.f = self.s.makefile('rwb')
        self.n = 0

    def call(self, method, **params):
        self.n += 1
        self.f.write((json.dumps({'id': self.n, 'method': method, 'params': params}) + '\n').encode())
        self.f.flush()
        r = json.loads(self.f.readline())
        if not r.get('ok'):
            raise RuntimeError('%s: %s' % (method, r.get('error')))
        return r['result']

    def run(self, command, **params):
        return self.call('engine.execute', command=command, params=params)


def widget(tree, name):
    if tree.get('name') == name:
        return tree
    for c in tree.get('children', []):
        w = widget(c, name)
        if w:
            return w
    return None


def main():
    os.makedirs(OUT, exist_ok=True)
    cfg = tempfile.mkdtemp(prefix='majestic-easegraph-gui-')
    # As the installer puts them.
    dest = os.path.join(cfg, 'Scripts', 'ScriptUI Panels', 'Majestic VFX')
    os.makedirs(dest)
    shutil.copy(PANEL, dest)
    scripts = os.path.join(cfg, 'Scripts', 'Majestic VFX')
    os.makedirs(scripts)
    shutil.copy(PANEL, scripts)
    env = dict(os.environ, EFFECTCRAFT_CONFIG_DIR=cfg, EFFECTCRAFT_HELPERS='0')
    app = subprocess.Popen([find_app(), '--control', str(PORT)], env=env)
    try:
        c = Control(PORT)
        listed = c.run('file.scripts.list')
        names = [(e['name'], e['panel']) for e in listed]
        check('M_EaseGraph is listed under Window and under File > Scripts',
              ('Majestic VFX/M_EaseGraph.jsx', True) in names and ('Majestic VFX/M_EaseGraph.jsx', False) in names, names)
        keys = json.dumps(c.run('shortcuts.list', query='M_EaseGraph'))
        check('Keyboard Shortcuts offers File > Scripts > Majestic VFX > M_EaseGraph.jsx', 'Majestic VFX/M_EaseGraph.jsx' in keys, keys[:300])

        # Position keys eased 50 % / speed 0 (Ease 50), both selected.
        c.run('script.run', name='setup.jsx', code='''
var comp = app.project.items.addComp("Ease", 1280, 720, 1, 10, 30); comp.openInViewer();
var l = comp.layers.addSolid([0.9, 0.3, 0.2], "Box", 120, 120, 1);
var p = l.transform.position; p.setValueAtTime(0, [200, 360]); p.setValueAtTime(2, [1080, 360]);
p.setTemporalEaseAtKey(1, [new KeyframeEase(0, 50)], [new KeyframeEase(0, 50)]);
p.setTemporalEaseAtKey(2, [new KeyframeEase(0, 50)], [new KeyframeEase(0, 50)]);
p.setSelectedAtKey(1, true); p.setSelectedAtKey(2, true);''')

        # A key for the launcher, pressed: the panel opens docked, showing the keys' curve.
        r = c.call('engine.execute', command='shortcuts.set',
                   params={'command': 'file.runScript', 'params': {'name': 'Majestic VFX/M_EaseGraph.jsx'}, 'keys': 'Cmd+Alt+Shift+F7'})
        check('it takes a keyboard shortcut', bool(r), r)
        c.call('ui.key', key='Cmd+Alt+Shift+F7')
        time.sleep(2)
        wins = c.run('scriptui.list')
        panel = next((w for w in wins if w['title'] == 'M_EaseGraph'), None)
        check('pressing the key opens M_EaseGraph (floating)', panel is not None and panel['kind'] == 'palette', wins)
        if not panel:
            return
        wid = panel['window']
        get = lambda: c.run('scriptui.get', window=wid)['root']
        tree = get()
        check('it shows the selected keys\' curve at once', widget(tree, 'bezier')['text'] == '0.5, 0, 0.5, 1',
              (widget(tree, 'bezier')['text'], widget(tree, 'status')['text']))
        check('My curves starts empty (no built-in curves)', widget(tree, 'library').get('draw', []) == []
              and widget(tree, 'empty')['text'] != '', widget(tree, 'empty')['text'])
        g = widget(tree, 'graph')
        gw, gh = g['bounds'][2], g['bounds'][3]
        els = {e['id']: e['rect'] for e in c.call('ui.elements', prefix='scriptui.%d.' % wid)}
        gid = 'scriptui.%d.graph' % wid
        check('its controls are on screen', gid in els and 'scriptui.%d.apply' % wid in els, sorted(els)[:12])
        c.call('ui.screenshot', path=os.path.join(OUT, '1_opened_by_key.png'))

        def at(x, v, lo=-0.15, hi=1.15):
            return {'id': gid, 'fx': (16 + (gw - 32) * x) / gw, 'fy': (gh - 16 - (gh - 32) * (v - lo) / (hi - lo)) / gh}

        # A real pointer drag: the out handle from (0.5, 0) to (0.7, 0.35).
        c.call('ui.drag', **{'from': at(0.5, 0), 'to': at(0.7, 0.35), 'steps': 16})
        time.sleep(0.5)
        text = widget(get(), 'bezier')['text']
        x1, y1 = [float(v) for v in text.split(',')[:2]]
        check('a mouse drag in the graph moves the handle', abs(x1 - 0.7) < 0.03 and abs(y1 - 0.35) < 0.04, text)
        # Shift held, dragged near the top: the handle lands on the top line.
        c.call('ui.drag', **{'from': at(x1, y1), 'to': at(0.6, 0.8), 'steps': 16, 'modifiers': {'shift': True}})
        time.sleep(0.5)
        text = widget(get(), 'bezier')['text']
        x1, y1 = [float(v) for v in text.split(',')[:2]]
        check('Shift-drag near the top puts the handle on the top line', abs(x1 - 0.6) < 0.03 and y1 == 1, text)
        # And near the bottom, on the bottom line.
        c.call('ui.drag', **{'from': at(x1, y1), 'to': at(0.4, 0.3), 'steps': 16, 'modifiers': {'shift': True}})
        time.sleep(0.5)
        text = widget(get(), 'bezier')['text']
        x1, y1 = [float(v) for v in text.split(',')[:2]]
        check('Shift-drag near the bottom puts it on the bottom line', abs(x1 - 0.4) < 0.03 and y1 == 0, text)
        c.call('ui.screenshot', path=os.path.join(OUT, '2_dragged.png'))

        # The yellow Apply, clicked with the pointer.
        aid = 'scriptui.%d.apply' % wid
        ap = widget(get(), 'apply')
        fill = [d for d in ap.get('draw', []) if d['op'] == 'fill']
        check('Apply is drawn yellow', bool(fill) and fill[0]['color'][0] > 0.8 and fill[0]['color'][2] < 0.4, fill[:1])
        c.call('ui.click', id=aid)
        time.sleep(0.4)
        got = c.run('script.run', name='read.jsx', code='''var p = app.project.activeItem.layer(1).transform.position;
var o = p.keyOutTemporalEase(1)[0]; [o.influence, o.speed]''')['result']
        check('clicking the yellow Apply eases the Position keys', abs(got[0] - 100 * x1) < 0.5 and abs(got[1]) < 1e-6, got)

        # The key again with the panel open: brought forward, the keys read again.
        c.run('script.run', name='ease90.jsx', code='''var p = app.project.activeItem.layer(1).transform.position;
p.setTemporalEaseAtKey(1, [new KeyframeEase(0, 50)], [new KeyframeEase(0, 90)]);
p.setTemporalEaseAtKey(2, [new KeyframeEase(0, 90)], [new KeyframeEase(0, 50)]);''')
        c.call('ui.key', key='Cmd+Alt+Shift+F7')
        time.sleep(1.5)
        wins = c.run('scriptui.list')
        tree = get()
        check('pressed again, no second window: the open one reads the keys again',
              len(wins) == 1 and widget(tree, 'bezier')['text'] == '0.9, 0, 0.1, 1',
              (len(wins), widget(tree, 'bezier')['text'], widget(tree, 'status')['text']))

        # Saving: My curves holds it; a double-click applies it; hovering names it.
        c.run('scriptui.set', window=wid, widget='bezier', value='0.5, 0, 0.5, 1')
        c.run('scriptui.set', window=wid, widget='name', value='Soft 50')
        c.call('ui.click', id='scriptui.%d.save' % wid)
        time.sleep(0.5)
        c.run('scriptui.click', window=wid, widget='linear')
        els = {e['id']: e['rect'] for e in c.call('ui.elements', prefix='scriptui.%d.' % wid)}
        lib = 'scriptui.%d.library' % wid
        check('the saved curve is in My curves', lib in els and len([d for d in widget(get(), 'library').get('draw', []) if d['op'] == 'fill']) == 1,
              els.get(lib))
        if lib in els:
            lw, lh = els[lib][2], els[lib][3]
            c.call('ui.click', id=lib, fx=22 / lw, fy=min(0.9, 22 / lh), count=2)
            time.sleep(0.5)
            got = c.run('script.run', name='read.jsx', code='''var p = app.project.activeItem.layer(1).transform.position;
var o = p.keyOutTemporalEase(1)[0], n = p.keyInTemporalEase(2)[0]; [o.influence, o.speed, n.influence, n.speed, p.valueAtTime(1, false)[0]]''')['result']
            check('a double-click on it applies it', abs(got[0] - 50) < 0.01 and abs(got[1]) < 1e-6 and abs(got[4] - 640) < 0.5, got)
            c.call('ui.move', id=lib, fx=22 / lw, fy=min(0.9, 22 / lh))
            time.sleep(0.4)
            hover = widget(get(), 'hover')['text']
            check('hovering it shows its name', hover == 'Soft 50', hover)
            c.call('ui.move', id=aid)
            time.sleep(0.4)
        c.call('ui.screenshot', path=os.path.join(OUT, '3_my_curves.png'))

        # Docked from the Window menu, the panel answers the key too (no floating one opens).
        c.run('scriptui.close', window=wid)
        c.run('window.scriptPanel', name='Majestic VFX/M_EaseGraph.jsx')
        time.sleep(1.5)
        wins = c.run('scriptui.list')
        dock = next((w for w in wins if w['kind'] == 'panel'), None)
        check('Window > Majestic VFX > M_EaseGraph.jsx docks it, on the keys curve', dock is not None
              and widget(c.run('scriptui.get', window=dock['window'])['root'], 'bezier')['text'] == '0.5, 0, 0.5, 1', wins)
        if dock:
            c.run('script.run', name='ease90.jsx', code='''var p = app.project.activeItem.layer(1).transform.position;
p.setTemporalEaseAtKey(1, [new KeyframeEase(0, 50)], [new KeyframeEase(0, 75)]);
p.setTemporalEaseAtKey(2, [new KeyframeEase(0, 75)], [new KeyframeEase(0, 50)]);''')
            c.call('ui.key', key='Cmd+Alt+Shift+F7')
            time.sleep(1.5)
            wins = c.run('scriptui.list')
            text = widget(c.run('scriptui.get', window=dock['window'])['root'], 'bezier')['text']
            check('the key with the docked panel open: it reads the keys, nothing else opens',
                  len(wins) == 1 and text == '0.75, 0, 0.25, 1', (wins, text))
            c.call('ui.screenshot', path=os.path.join(OUT, '4_docked.png'))
    finally:
        if '--keep' not in sys.argv:
            try:
                Control(PORT).call('app.quit', force=True)
            except Exception:
                pass
            try:
                app.wait(20)
            except subprocess.TimeoutExpired:
                app.kill()
            shutil.rmtree(cfg, ignore_errors=True)
    print('M_EaseGraph GUI tests: %s (screenshots in %s)' % ('all passed' if not failures else '%d failed' % len(failures), OUT))


main()
sys.exit(1 if failures else 0)
