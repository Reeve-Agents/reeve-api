# Local Indonesian voice-note test: RQ-050

On 2026-12-21, two local multilingual models transcribed 20 synthetic Indonesian business notes. Small made fewer word errors on this set, while base ran faster and used less peak process memory. This is a small, clean synthetic test, not evidence of performance on real owners or other devices. No model service was called and no real voice was recorded.

## Method

Apple M5 MacBook, 16 GiB RAM, macOS 26.5.1; whisper.cpp 1.9.6 via locally installed `whisper-cli`. The macOS Indonesian voice Damayanti read the committed reference lines; each clip was converted to 16 kHz mono WAV. Each clip used a fresh process, four CPU threads, GPU disabled, Indonesian language forced, default decoding. Timing includes process startup and model load but excludes audio generation and model download. The Mac was not isolated from other system activity, so times are indicative. Local model weights were downloaded from the public whisper.cpp model repository; no weights or audio are committed. Electricity, storage and labour are not included in the Rp0 service fee.

Word error rate (WER) is (substitutions + deletions + insertions) divided by reference word count, using word-level edit distance after Unicode normalization, case-folding and punctuation removal. Numbers in these references are written as words. Total WER divides total errors by total reference words, not by the number of clips. Speed is total audio duration divided by total elapsed wall time, including process startup. Peak is the largest per-process maximum resident set size reported by macOS `time -l`, not total system memory or a GPU measurement. Each model saw the same generated audio.

| Model | Errors / reference words | Total WER | Audio seconds / elapsed second | Largest process peak RSS |
|---|---:|---:|---:|---:|
| base | 15 / 140 | 10.71% | 2.57 | 389.9 MiB |
| small | 5 / 140 | 3.57% | 0.90 | 869.5 MiB |

## Per clip

Clip numbers match the line numbers in [the reference texts](../../../../scripts/rnd/fixtures/voice-local-id.txt). Percentages are per-clip WER; a short clip makes one error a large percentage.

| Clip | Reference words | Base errors | Base WER | Small errors | Small WER |
|---|---:|---:|---:|---:|---:|
| 01 | 7 | 1 | 14.3% | 0 | 0.0% |
| 02 | 6 | 0 | 0.0% | 0 | 0.0% |
| 03 | 7 | 0 | 0.0% | 1 | 14.3% |
| 04 | 7 | 1 | 14.3% | 0 | 0.0% |
| 05 | 7 | 3 | 42.9% | 0 | 0.0% |
| 06 | 6 | 0 | 0.0% | 0 | 0.0% |
| 07 | 7 | 1 | 14.3% | 1 | 14.3% |
| 08 | 6 | 0 | 0.0% | 0 | 0.0% |
| 09 | 7 | 0 | 0.0% | 0 | 0.0% |
| 10 | 7 | 2 | 28.6% | 0 | 0.0% |
| 11 | 9 | 1 | 11.1% | 1 | 11.1% |
| 12 | 6 | 1 | 16.7% | 0 | 0.0% |
| 13 | 7 | 0 | 0.0% | 0 | 0.0% |
| 14 | 8 | 0 | 0.0% | 0 | 0.0% |
| 15 | 7 | 1 | 14.3% | 1 | 14.3% |
| 16 | 8 | 1 | 12.5% | 1 | 12.5% |
| 17 | 7 | 0 | 0.0% | 0 | 0.0% |
| 18 | 7 | 1 | 14.3% | 0 | 0.0% |
| 19 | 7 | 2 | 28.6% | 0 | 0.0% |
| 20 | 7 | 0 | 0.0% | 0 | 0.0% |

## Reproduce and limits

Run `python3 scripts/rnd/voice-local-test.py` on macOS with Damayanti installed, `say`, `ffmpeg`, `ffprobe`, `curl`, and whisper.cpp 1.9.6 available on PATH. The script downloads the public base and small multilingual files if absent into the untracked `.voice-lab` directory, creates synthetic audio there and writes detailed results there. The repository model download URLs track upstream main, so future model files or tool versions may differ; record their versions before comparing runs. The script overwrites only files it creates in `.voice-lab`. Downloading files needs network access, while inference runs locally. Do not place real recordings there.

One synthetic voice, a single laptop and 20 brief phrases do not represent accents, noise, code-switching, recordings from phones or production workloads. [AWAITING DATA: consented real-voice accuracy, privacy review, phone RAM and speed, and performance on entry-level devices.] The owner must review a transcript before an action. No threshold for acceptable accuracy has been established.
