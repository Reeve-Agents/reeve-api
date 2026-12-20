#!/usr/bin/env python3
"""Run a synthetic Indonesian transcription benchmark on macOS. No cloud inference."""
import json
import re
import subprocess
import sys
import time
import unicodedata
from pathlib import Path

root = Path(__file__).resolve().parents[2]
work = root / '.voice-lab'
models = work / 'models'
work.mkdir(exist_ok=True)
models.mkdir(exist_ok=True)
refs = (root / 'scripts/rnd/fixtures/voice-local-id.txt').read_text().splitlines()

def run(args, **kw):
    return subprocess.run(args, check=True, **kw)

def words(text):
    return re.findall(r'[^\W_]+', unicodedata.normalize('NFKC', text).casefold(), re.UNICODE)

def errors(a, b):
    row = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        nxt = [i]
        for j, y in enumerate(b, 1):
            nxt.append(min(nxt[-1] + 1, row[j] + 1, row[j-1] + (x != y)))
        row = nxt
    return row[-1]

for model in ('base', 'small'):
    path = models / f'ggml-{model}.bin'
    if not path.exists():
        url = f'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-{model}.bin'
        tmp = path.with_suffix('.download')
        run(['curl', '--fail', '--location', '--retry', '3', '--output', str(tmp), url])
        tmp.rename(path)

result = []
for i, ref in enumerate(refs, 1):
    aiff, wav = work / f'{i:02}.aiff', work / f'{i:02}.wav'
    run(['say', '-v', 'Damayanti', '-o', str(aiff), ref])
    run(['ffmpeg', '-hide_banner', '-loglevel', 'error', '-y', '-i', str(aiff), '-ar', '16000', '-ac', '1', str(wav)])
    duration = float(run(['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', str(wav)], capture_output=True, text=True).stdout)
    for model in ('base', 'small'):
        out = work / f'{model}-{i:02}'
        start = time.monotonic()
        cmd = ['/usr/bin/time', '-l', 'whisper-cli', '-ng', '-t', '4', '-l', 'id', '-m', str(models / f'ggml-{model}.bin'), '-f', str(wav), '-otxt', '-of', str(out), '-np']
        proc = run(cmd, capture_output=True, text=True)
        elapsed = time.monotonic() - start
        match = re.search(r'^\s*(\d+)\s+maximum resident set size', proc.stderr, re.M)
        if not match:
            sys.exit('Failed to read peak resident memory from time output')
        hypothesis = out.with_suffix('.txt').read_text().strip()
        expected = words(ref)
        result.append({'clip': i, 'model': model, 'reference_words': len(expected), 'errors': errors(expected, words(hypothesis)), 'audio_seconds': duration, 'wall_seconds': elapsed, 'peak_rss_bytes': int(match.group(1)), 'hypothesis': hypothesis})
        (work / 'results.json').write_text(json.dumps(result, indent=2, ensure_ascii=False) + '\n')
        print(model, i, 'errors', result[-1]['errors'], 'elapsed', round(elapsed, 2), flush=True)
