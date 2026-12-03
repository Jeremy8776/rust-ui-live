"""Direct native integration checks. Standard library only; no screen control."""
import argparse
import json
import math
from pathlib import Path
import statistics
import subprocess
import time

parser = argparse.ArgumentParser()
parser.add_argument('--framework', choices=['egui', 'iced'], required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
folder = root / '.local' / f'check-{args.framework}-{time.time_ns()}'
folder.mkdir(parents=True)
config, session, status = (folder / name for name in ['live.json', 'session.json', 'status.json'])
baseline = json.loads((root / 'crates/sample/defaults.json').read_text())
config.write_text(json.dumps(baseline))
restore = folder / 'restore.json'
restore.write_text(json.dumps({'sample_state': {'name': 'State survives', 'counter': 7, 'selected': 'Shortcuts', 'quick_actions': False, 'scroll_y': 200.0}}))
binary = root / 'target/debug' / ('rust-ui-live-demo.exe' if args.framework == 'egui' else 'rust-ui-live-iced.exe')
cli = root / 'target/debug/rust-ui-live.exe'

def command(name, revision=None, changes=None, ok=True):
    words = [str(cli), name, '--session', str(session)]
    if revision is not None: words += ['--revision', str(revision)]
    for key, value in (changes or {}).items(): words += ['--set', f'{key}={json.dumps(value)}']
    result = subprocess.run(words, text=True, capture_output=True, timeout=5)
    expected = 0 if ok else 1
    assert result.returncode == expected, (name, result.returncode, result.stderr, result.stdout)
    return json.loads(result.stdout)

def wait_for(predicate, seconds=5):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        try:
            value = json.loads(status.read_text())
            if predicate(value): return value
        except (OSError, json.JSONDecodeError): pass
        time.sleep(.005)
    raise AssertionError('Timed out waiting for app-reported view/layout status')

def observe(response):
    revision = response['state']['revision']
    return wait_for(lambda value: value['ui_revision'] == revision)

log = (folder / 'stderr.log').open('w')
process = subprocess.Popen([str(binary), '--config', str(config), '--session', str(session), '--status-file', str(status), '--restore-state', str(restore)], cwd=root, stderr=log)
checks = []
try:
    first = wait_for(lambda value: value['error'] is None)
    initial = command('describe')
    assert len(initial['schema']['properties']) == 9
    assert first['sample_state']['name'] == 'State survives' and first['sample_state']['counter'] == 7
    original = config.read_bytes()
    preview = command('preview', initial['state']['revision'], {'sidebar_width': 200, 'row_spacing': 22})
    observed = observe(preview)
    assert preview['state']['dirty'] and config.read_bytes() == original
    if args.framework == 'egui': assert abs(observed['sidebar_width'] - 200) < 1
    refined = command('preview', preview['state']['revision'], {'sidebar_width': 220})
    observe(refined)
    undone = command('undo', refined['state']['revision'])
    assert observe(undone)['values']['sidebar_width'] == 200
    saved = command('save', undone['state']['revision'])
    observe(saved)
    assert not saved['state']['dirty'] and json.loads(config.read_text())['values']['sidebar_width'] == 200
    command('preview', initial['state']['revision'], {'sidebar_width': 210}, ok=False)
    bad = command('preview', saved['state']['revision'], {'sidebar_width': 210, 'font_size': 999}, ok=False)
    assert bad['state']['document']['values']['sidebar_width'] == 200
    content = command('preview', bad['state']['revision'], {'heading': 'Live heading', 'sidebar_visible': False, 'fixture': 'loading'})
    hidden = observe(content)
    assert hidden['values']['heading'] == 'Live heading' and not hidden['values']['sidebar_visible']
    if args.framework == 'egui': assert hidden['sidebar_width'] == 0
    unhidden = command('undo', content['state']['revision']); observe(unhidden)
    pending = command('preview', unhidden['state']['revision'], {'sidebar_width': 210})
    observe(pending)
    manual = json.loads(config.read_text()); manual['values']['sidebar_width'] = 260
    config.write_text(json.dumps(manual))
    wait_for(lambda value: value['conflict'])
    conflict = command('inspect')
    command('save', conflict['state']['revision'], ok=False)
    command('undo', conflict['state']['revision'], ok=False)
    reverted = command('revert', conflict['state']['revision'])
    assert observe(reverted)['values']['sidebar_width'] == 260
    config.write_text('{')
    invalid = wait_for(lambda value: value['error'] is not None)
    assert invalid['values']['sidebar_width'] == 260
    config.write_text(json.dumps(baseline))
    wait_for(lambda value: value['error'] is None and value['values'] == baseline['values'])
    checks += ['describe', 'temporary batched preview', 'refinement', 'undo', 'save', 'stale revision rejection', 'whole-batch validation', 'live text, visibility and isolated fixture', 'manual conflict protection', 'revert', 'invalid-file recovery']
    samples = []
    for index in range(30):
        candidate = json.loads(json.dumps(baseline)); candidate['values']['sidebar_width'] = 230 + index % 2
        started = time.monotonic(); config.write_text(json.dumps(candidate))
        actual = wait_for(lambda value: value['values']['sidebar_width'] == candidate['values']['sidebar_width'] and value['error'] is None)
        samples.append((time.monotonic() - started) * 1000)
        assert actual['pid'] == first['pid']
        assert actual['sample_state']['name'] == 'State survives' and actual['sample_state']['counter'] == 7
    checks.append('30 manual saves in the same native process with input preserved')
    current = command('inspect'); command('close', current['state']['revision'])
    process.wait(timeout=5)
    assert not session.exists(), 'Normal close must remove its session manifest'
    # Saved presentation values restore in a completely new application process.
    process = subprocess.Popen([str(binary), '--config', str(config), '--session', str(session), '--status-file', str(status)], cwd=root, stderr=log)
    restored = wait_for(lambda value: value['pid'] != first['pid'] and value['values']['sidebar_width'] == 231)
    checks.append('saved values restored in a fresh native process')
    current = command('inspect'); command('close', current['state']['revision']); process.wait(timeout=5)
    result = {'framework': args.framework, 'checks': checks, 'sample_count': len(samples), 'median_ms': round(statistics.median(samples), 1), 'p95_ms': round(sorted(samples)[math.ceil(.95*len(samples))-1], 1), 'measurement': 'save to app-reported egui layout pass or Iced view construction; not physical display latency'}
    (folder / 'result.json').write_text(json.dumps(result, indent=2)+'\n')
    print(json.dumps(result, indent=2))
finally:
    if process.poll() is None: process.terminate(); process.wait(timeout=5)
    log.close()
