"""Times the Majestic VFX effects inside EffectCraft itself (1080p, its real render path).

    python tools\\bench_effectcraft.py standard|fast [out.json] [M_Name ...]

Runs effectcraft-cli in one session with a temporary settings folder (nothing is installed):
`standard` loads the plug-ins in dist\\MajesticVFX and the time-only helper, `fast` the native
helper. Each effect sits on an adjustment layer over a picture; three frames are saved with it
and without it, and the median difference is printed in milliseconds.
"""
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CLI = next(p for p in (
    os.environ.get('EFFECTCRAFT_CLI', ''),
    os.path.join(os.environ.get('LOCALAPPDATA', ''), 'Programs', 'ArtCraft', 'EffectCraft', 'effectcraft-cli.exe'),
    os.path.join(os.environ.get('ProgramFiles', ''), 'ArtCraft', 'EffectCraft', 'effectcraft-cli.exe')) if p and os.path.exists(p))


class Session:
    def __init__(self, env):
        self.p = subprocess.Popen([CLI, 'mcp', '--empty'], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, env=env, text=True, encoding='utf-8')
        self.n = 0
        self.call('initialize', {'protocolVersion': '2024-11-05', 'capabilities': {}, 'clientInfo': {'name': 'bench', 'version': '1'}})

    def call(self, method, params):
        self.n += 1
        self.p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': self.n, 'method': method, 'params': params}) + '\n')
        self.p.stdin.flush()
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError('EffectCraft ended')
            m = json.loads(line)
            if m.get('id') == self.n:
                return m

    def run(self, command, **params):
        r = self.call('tools/call', {'name': 'execute_command', 'arguments': {'command': command, 'params': params}})
        res = r.get('result', {})
        text = ' '.join(c.get('text', '') for c in res.get('content', []))
        if 'error' in r or res.get('isError'):
            raise RuntimeError(f'{command}: {r.get("error") or text}'[:300])
        return text


def main():
    if sys.argv[1:2] not in (['standard'], ['fast']):
        sys.exit(__doc__)
    mode = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else None
    names = sys.argv[3:]
    if not names:
        # The effects that are plug-ins in Standard; the others run in the helper either way.
        names = sorted(f[:-5] for f in os.listdir(os.path.join(ROOT, 'dist', 'MajesticVFX')) if f.endswith('.wasm'))
    tmp = tempfile.mkdtemp(prefix='majestic-bench-')
    helper = os.environ.get('MAJESTIC_HELPER') or os.path.join(ROOT, 'dist', 'MajesticVFX-Helper', 'effectcraft-helper-majestic.exe')
    env = dict(os.environ, EFFECTCRAFT_CONFIG_DIR=os.path.join(tmp, 'cfg'))
    if mode == 'fast':
        env['EFFECTCRAFT_HELPER_PATH'] = helper
    else:
        os.makedirs(os.path.join(tmp, 'h'))
        shutil.copy(helper, os.path.join(tmp, 'h', 'effectcraft-helper-majestic-time.exe'))
        env['EFFECTCRAFT_HELPER_PATH'] = os.path.join(tmp, 'h')
    s = Session(env)
    try:
        if mode != 'fast':
            s.run('effect.plugins.load', folder=os.path.join(ROOT, 'dist', 'MajesticVFX').replace('\\', '/'))
        s.run('effect.helpers.scan')
        png = os.path.join(tmp, 'f.png').replace('\\', '/')

        def frames(name):
            s.run('comp.new', name=name, width=1920, height=1080, frameRate=30, duration=2, background='#000000')
            s.run('layer.newSolid', color='#7a7a7a')
            s.run('layer.newText', text='MAJESTIC', size=320, fill='#ffffff', position=[960, 640])
            s.run('layer.newAdjustment', name='Fx')
            if name.startswith('M_'):
                s.run('effect.apply', effect=name)
                try:
                    s.run('prop.set', layer='#1', path='effects/#1/progress', value=50)
                except RuntimeError:
                    pass
            ms = []
            for f in (10, 11, 12, 13):
                t = time.perf_counter()
                s.run('comp.saveFrameAs', path=png, time=f / 30, transparent=False)
                ms.append((time.perf_counter() - t) * 1000)
            return statistics.median(ms[1:])

        base = min(frames('none'), frames('none again'))
        res = {'_base': base}
        print(f'{mode}: a frame without an effect takes {base:.0f} ms', flush=True)
        for n in names:
            try:
                res[n] = max(frames(n) - base, 0.0)
                print(f'{n:<20} {res[n]:8.1f} ms', flush=True)
            except RuntimeError as e:
                print(f'{n:<20} {e}', flush=True)
        if out:
            json.dump(res, open(out, 'w'))
    finally:
        s.p.kill()
        s.p.wait()
        shutil.rmtree(tmp, ignore_errors=True)


main()
