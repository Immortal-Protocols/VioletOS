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

## Evals of the companion as people use it

The tables above measure a standalone coding harness on specified tasks. The suite directory also measures the companion itself: the builder the Mac app runs, given what a person says, and conversation while it builds.

```sh
SUITE=benchmarks/local-companion/suite
python3.12 $SUITE/walkthrough.py --build-port 8081 --out build/evals/walkthrough.jsonl
python3.12 $SUITE/talk_eval.py --voice-port 8080 --build-port 8081 --out build/evals/talk.jsonl
python3.12 $SUITE/summary.py build/evals/*.jsonl
python3.12 $SUITE/test_walkthrough.py                             # the judges themselves; no model
```

**Servers.** Each suite takes a port per lane. If nothing answers on a port, the suite starts a server there through [inkling_launch.py](../../companion/mac/violet_rose/inkling_launch.py), which the Mac app also uses, and stops it at the end (`--environment DIR` names the model environment). If a server already answers, it is used as it is, and the results record its flags as unknown. `--no-launch` never starts one. Each server holds about 18 GB. A started server is sent one small request before anything is measured, because it answers `/health` before the model is loaded, and it stops by itself if the suite is killed.

**Results are comparable only between servers started with the same flags.** With two loop passes Inkling's output is degenerate (empty code fences up to the token limit, garbled tool calls). Without the DFlash2 drafter it decodes about ten times slower (about 17 tokens/s against 90 to 180). The first line of each results file says whether the suite started the server and with which flags. Treat numbers from a server of unknown flags as a smoke test.

**Walkthrough** ([walkthrough.py](suite/walkthrough.py)). 28 asks the way a person says them ("Build a solitaire app for me?", "coin flip", "something to track how much water I drink"), 17 for tuning and 11 held out (`--split`). Two of the held-out asks come from a real session on December 2, 2026: a stock tracker whose stocks are named while it is being built (the ask carries those additions, and its judge wants prices fetched, not typed in), and an alarm clock, which must ask for sound and ring within a day of the fake clock. The builder gets only those words, in a workspace the walkthrough makes for itself (`build/walkthrough-workspace`) and empties of earlier apps before every ask, so no ask is taken for a change to an app already there. The source of each built app is kept next to the results (`walkthrough-apps/`). A judge then plays the app on the fake screen ([play.py](suite/play.py)): it taps, drags and lets time pass on a fake clock, and reads back the texts, buttons, shapes and pixels on the screen. It does not read the code.

| Column | Meaning |
| --- | --- |
| built | The builder returned ok. Its own check passed. |
| played | Built Python apps: the ones the ask's own judge played. hard, soft and hollow count only these. |
| hard | Every hard check held. Hard checks use only the screen: the app starts, answers taps, survives 60 seeded random taps after a relaunch, and behaves as the app the ask names (tic tac toe marks stay where they were put and the game ends with a result, whether two people take turns or the phone plays the other side; a tip equals bill times percent wherever the bill goes; solitaire cards stay put unless moved; a die's faces come back, where a count only climbs). |
| soft | Every soft check held too. Soft checks assume more than the ask says: a labelled control, a Klondike rule, a win said exactly when three marks line up. Two are about the drawing: nothing is cut off by the screen's edge, and no text is written and then painted over in the same frame. A tap or a key off the screen's edge is never delivered, so an app cannot pass on a control nobody could press. |
| hollow | Played but not hard: an app that runs and is not what was asked for. This is the number to drive to zero. |
| rust runs | Rust apps that run, of the Rust apps built. A Rust app (the builder writes one only when Rust or its hardware is asked for; no ask here is) has no player yet: it is built for the Mac and fed 40 scripted taps, on its own buttons and elsewhere, and passes when it survives them and its frames change. A frame is its words and buttons only: what it draws on a canvas, and what a tick moves, is not seen (`violet::ui`'s fake mode would have to trace them). That cannot tell a snake game from a counter, or a snake that is drawn from one that is not, so these are never counted as hard or hollow. |
| unjudged | Built apps nothing here could judge: a Rust app on a Mac without the Rust toolchain. |

Every ask has a hand-written reference app in [suite/fixtures](suite/fixtures), and eleven more are apps the local model built that a judge once got wrong: tic tac toe and connect four against the phone, flashcards turned by tapping the card, a to-do list typed on a keyboard, a scoreboard with an undo count, an interval timer with settings, a to-do list whose field is tapped to bring up small letters, a water tracker that adds a history line per glass, a scoreboard with "PLAYER 1" over each score, a tip calculator that draws its chosen field a second time, an eight ball with a list of recent answers. Seven `ok_*` apps are right in a way a judge once failed: a count whose word follows it ("1 glass", "2 glasses"), flashcards whose second tap goes on to the next card, a tic tac toe that lights up the last move, a connect four whose disc is drawn falling. Seventeen `wrong_*` apps are wrong in one way a judge once passed (a point that wipes the other side's score, marks that vanish or are replaced by a tap on a taken cell, discs that stack from the top or all land in the bottom row, words with no backs, a list or a count that saves only a setting, the first item or one tap late, a list that shows something other than what was typed on its keys): each must fail the check named for it in the test. The host test proves that each judge passes its own apps, and fails two hollow solitaires (a counter with that title, and a screen of cards that only reshuffles), an app that raises on a tap, one that hangs, 23 pairings of an app with an ask it is not, and built apps with their fault put back (a row of three that goes unnoticed, a list that is not saved, a count painted over). `WALKTHROUGH_CROSS=1` runs the whole table, all 62 apps against all 26 asks, in about two minutes. The apps that pass an ask not their own are counters to a judge ("a counter for my pushups" asks for nothing a judge could hold against a tip calculator, a scoreboard or a deck's tally), and nine leaks the test lists as `LEAKS` until their judges are tightened: the built flashcards as an eight ball and a tip calculator, the built interval timer as a tip calculator and a die, the eight ball's and the water tracker's saved histories as lists (the judge cannot type into them), and a tic tac toe that never says who won (that check is soft). `walkthrough.py --judge ASK FILE` judges any Python app file. A judged app runs sandboxed: no network, writes only in its data directory, and no reads under `/Users` beyond its own files. An app that hangs fails after one 20-second wait; no app is judged for more than four minutes.

**Talk while building** ([talk_eval.py](suite/talk_eval.py)). One long build runs on the build lane (a 1500-token generation, or a real build with `--build-ask`). Meanwhile short chat turns go to the voice lane. A server takes one request at a time and answers HTTP 429 otherwise, so a refused turn is sent again until it is answered. Its latency is the whole wait. A turn is answered when the reply has words in it. The run passes when every turn was answered first try and the build completed. Give both lanes the same port to measure one lane. `--effort none` sends `reasoning_effort` with every request, as the companion does; nanoattention's own adapter refuses the field.

Measurements, December 2, 2026, M4 Max, servers started by hand with three passes and the drafter (flags not recorded by the suite, other work sharing both servers and the machine, so read them as a smoke test):

| Mode | Turns during the build | Answered first try | Median | p90 | Build |
| --- | ---: | ---: | ---: | ---: | --- |
| Two lanes | 8 | 8 | 0.45 s | 0.64 s | 1500 tokens in 15.7 s |
| One lane | 1 | 0 | 11.6 s | 11.6 s | 1500 tokens in 11.2 s |

Final run, December 2, 2026, M4 Max (128 GB), both lanes started through `inkling_launch.py` (three passes, drafter, the companion's `nano_server.py`), nothing else using them:

| Run | Result |
| --- | --- |
| Walkthrough, 26 asks | 26 built, 26 passed every hard check, 22 every soft check; median 49 s, p90 111 s per app (solitaire 111 s) |
| Talk while building, two lanes, a real solitaire build (139 s) | 8 of 8 turns answered first try, median 0.59 s, p90 2.58 s |
| Talk while building, one lane | the only turn refused 11 times, answered after 16.1 s |

Run of December 3, 2026, after the builder's prompts changed for the session described above (the network call, sound, additions), on a lane of its own while another companion was running on the same Mac: 28 asks, 28 built, 23 passed every hard check, 20 every soft check; median 73 s, p90 135 s (stocks 298 s, alarm 242 s). The two new asks passed. Five that passed on December 2 did not: memory (a tap turned a different card than the one tapped), connect four (taps on the board dropped nothing), scoreboard and solitaire failed their judges on what the app did, and the interval timer shows its phase by which of two buttons is lit, which its judge cannot read. No builder check caught the four real ones. The December 2 score was reached by correcting the builder against that run's own apps, so a change of prompt that makes the model write different apps is the fairer measure: about four in five.

The first walkthrough on December 2, before the judges and the builder were corrected from it, built 24 and passed 17. The 9 held-out asks were read during that correction, so they no longer count as unseen.

With one lane the only turn was refused 9 times and answered after the build. An earlier pair of runs the same day gave 0.51 s and 0.69 s on two lanes, and one turn after 46.0 s on one lane. The older suites ([runner.py](suite/runner.py), [voice_eval.py](suite/voice_eval.py)) take `--port` as before and start a server the same way when none answers.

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
