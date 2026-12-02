# Violet companion local coding benchmarks

Inkling 2 Mini with nanoattention completed all three harder builds on an M4 Pro Mac mini. Qwen packaged all three, but none finished the independent event-loop checks. These results support trying Inkling in a disposable companion integration. The measured entry point was a standalone coding harness.

## Results

Each cell gives warm elapsed seconds from task submission to the first passing build, or the elapsed time when a failed run ended. Each model attempted each task once, one model at a time. A passing run had to write the files, call the real Violet Python builder and pass the behavior checks. Models could repair their code using the tool output. No model weights are needed to replay the submissions.

| Synthetic build | Inkling 2 Mini, nanoattention | Qwen3.5-35B-A3B-4bit, MLX |
| --- | ---: | ---: |
| Counter with saved state | Fail 274.44 | Fail 70.78 |
| Silent playlist controller | Pass 9.83 | Fail 137.21 |
| Persistent FIFO outbox | Pass 12.00 | Pass 12.39 |
| Stock reservation desk | Pass 32.34 | Fail 120.58 |
| Ledger with persistent undo/redo | Pass 66.04 | Fail 143.06 |
| Ticket dispatch with lost acknowledgements | Pass 67.33 | Fail 185.64 |

Qwen built the better counter. Its counting, undo and persistence worked when the audit allowed the label and value on separate lines. Its Undo label clipped. Inkling placed the tap regions one row too low. Both outboxes handled the queue semantics, and both attempted audio despite the silent-app instruction. Inkling saved the whole queue state together. Qwen used three writes.

The harder round required separate domain and UI source files. The harness assembled them into the single script consumed by the Violet packager. Inkling repaired missing imports on the last two tasks. Qwen first packaged stock, ledger and dispatch at 55.48, 96.16 and 79.56 seconds. Its stock and ledger failed to consume the input sequence; dispatch timed out. A separate holdout exercised both alternating journal slots, a second tap sequence, relaunch, and migration of legacy dispatch data. All three final Inkling packages passed. Journal slot *names* were not graded: Inkling used journal_a and journal_b on two apps. All scores describe synthetic checks on the Mac, including simulated power loss and delivery acknowledgements.

## Evidence

The [first round](ladder/) and [harder round](hard/) contain identical prompts for both models, final submitted sources, independent judges and per-turn JSONL records. The summary rows include first edit, first packaging and elapsed time. The hard-round clock used a 12-turn limit and a 160-second soft budget checked between turns. The first round used 240 seconds. Original time limits allowed an in-flight request or build to finish. Paths and incidental macOS cache diagnostics in traces have been normalized. Historical driver snapshots preserve the original experiment structure.

The [baseline directory](baseline/) contains earlier exploratory runs with different prompts, tools and timing boundaries:

| Earlier run | Observed outcome |
| --- | --- |
| Terra Fast / Codex CLI | Tap game 20.48 s, music app 24.62 s, mock Chariot app 35.28 s. Three concurrent runs with an existing CLI profile. |
| Qwen / original scoped tools | Empty-file Tap Tally, revision and mock install passed in 38.26 s; another run exhausted its turn budget. Separate 256-token coding probes measured 89.7 and 90.5 generated tokens/s. |
| Inkling IQ4_NL / Codex CLI | Stream interrupted around 14m25s. Saved game passed independent gameplay verification after the run. |
| Inkling / Aider | oMLX finished in 179.59 s and passed gameplay. Nanoattention finished in 212.05 s with no visible frames. A 53.88 s repair passed gameplay, but the launcher title still failed. Main coding responses measured 50.4 and 67.6 decode tokens/s respectively. |
| Inkling / custom tools | oMLX verified the tap game at 54.59 s and mock installed at 78.03 s, exhausting its 18 turns before revision. Nanoattention verified at 64.26 s, mock installed at 67.03 s and finished the revision at 72.34 s. |

Earlier baselines use mocked phone, install, deployment or publication boundaries where applicable. Historical scripts are text snapshots with normalized paths. Runtime logs, model reasoning, personal profiles and caches are excluded.

## Replay or generate

Run from the VioletOS checkout on macOS with Python 3.12 and its sandbox-exec utility. Use a prepared Violet font atlas from a Python package build, or generate it with the repository's font_atlas example. The runner uses a fresh workspace under /private/tmp, prints its path, and keeps sources, artifact and results.jsonl there for inspection. A failing replay exits 1. Repeating a failed submission is an expected outcome for six of the twelve entries above.

```sh
ROOT="$PWD"
mkdir -p "$ROOT/build"
(cd apps && cargo run --release --example font_atlas -p violet -- "$ROOT/build/violet-font.bin")
BENCH=benchmarks/local-companion/run.py
python3.12 "$BENCH" replay hard nano dispatch --font build/violet-font.bin
python3.12 "$BENCH" replay ladder qwen outbox --font build/violet-font.bin
```

For a fresh Qwen run, use the Python environment containing mlx-vlm and the companion's Rose dependencies. Pass the existing local model snapshot. The separate --host-python option selects the interpreter used to build and run generated apps (default /opt/homebrew/bin/python3.12).

```sh
HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1 "$MODEL_PYTHON" "$BENCH" generate hard qwen stock \
  --checkpoint "$QWEN_SNAPSHOT" --font build/violet-font.bin
```

For Inkling, start the loopback OpenAI-compatible adapter from the [nanoattention v0.3.4 release](https://github.com/justrach/nanoattention/releases/tag/v0.3.4), commit b5f30899256a62a8095a61c06825faefade18c99. Supply local paths to the native binary, the thinkingmachines/Inkling-2-Mini snapshot and the incoai/Inkling-2-Mini-DFlash2 draft. The model alias exposed by that adapter is flint.

```sh
HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1 "$MODEL_PYTHON" "$NANO_SRC/tools/inkling_adapter.py" "$INKLING_SNAPSHOT" \
  --engine native --binary "$NANO_BINARY" --draft "$DFLASH_SNAPSHOT" \
  --knobs "$NANO_SRC/src/mega/presets/inkling.json" --loop-passes 3 --loopcd off \
  --context 32768 --max-tokens 4096 --port 8080
# In a second terminal, from the VioletOS checkout
python3.12 benchmarks/local-companion/run.py generate hard nano stock --font build/violet-font.bin --port 8080
```

Stop the adapter after the run. Each generate invocation warms its backend before timing the task. Pick the suite and task from the table and the corresponding prompts directory. The original machine had a 14-core M4 Pro and 64 GiB unified memory. The original builder checkout was c83b09147d9eab0a2b497d626c9d2228e26e43f8. The reusable runner builds with the current checkout. Replaying or regenerating measures a new run.
