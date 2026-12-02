Violet Agent local benchmark on Roses-Mac-Mini, 2 December 2026
M4 Pro, 14 cores, 64 GiB, macOS 27.2.1. Existing model weights only.
For a repeat on this Mac, extract into an empty disposable directory. Run the following from that directory, one process at a time. The scripts expect the existing cached weights, VioletOS checkout and Rose Python virtual environment. Use a new scratch HOME and TMPDIR. The Git archive supplies only tracked source and bundled test assets.

mkdir scratch
git -C <home>/VioletOS archive d50e353 companion/mac/violet_rose companion/mac/roseos/prototypes/voice-phone-demo/rose companion/mac/roseos/workspace | tar -x
export TMPDIR="$PWD/scratch"
for test in bench.py full_final.py; do
  for backend in ollama mlx; do
    env -i PATH=/opt/homebrew/bin:/usr/bin:/bin HOME="$TMPDIR" TMPDIR="$TMPDIR" TRANSFORMERS_OFFLINE=1 HF_HUB_OFFLINE=1 PYTHONDONTWRITEBYTECODE=1 <home>/VioletOS/build/rose-env/bin/python "$test" "$backend"
  done
done
env -i PATH=/opt/homebrew/bin:/usr/bin:/bin HOME="$TMPDIR" TMPDIR="$TMPDIR" TRANSFORMERS_OFFLINE=1 HF_HUB_OFFLINE=1 PYTHONDONTWRITEBYTECODE=1 <home>/VioletOS/build/rose-env/bin/python route.py

Results include backend startup through final decision, with first accepted write as first usable response. Model memory is MLX peak allocator usage or Ollama's reported VRAM. Absolute paths in logs belong to the original disposable run. The full test uses the real Violet build and fake screen, persisted data across process restarts, an older Undo tap location, and a +2 change. The font atlas is from the shared Chariot checkout's existing build. The earlier trial without the font is excluded. Install, deploy, and publish are mock boundaries. No real credentials or user data enter the tests.

Typed route.py used the actual local-chat branch conductor, model, and runtime, and mocked Codex and the speaker. Greeting produced its first speech fragment in 0.211 s after model load. The app request reached the mock Codex submit method. Disregard the app-route elapsed field because the observer also waited for mock speech. Two model-free companion tests passed in 2.242 s: Integration.test_two_apps_targeted_actions_cancel_one_and_retrieve_after_restart and Integration.test_failure_and_late_completion_do_not_revive_cancelled_task in rose.tests.test_codex. The isolated Codex CLI profile reported Not logged in.
