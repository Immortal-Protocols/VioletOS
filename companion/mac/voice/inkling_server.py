"""Launch Violet's pinned Inkling adapter for the lifetime of the Mac app."""

import json
import os
from pathlib import Path
import signal
import sys
import threading
import time


def _is_quantized_checkpoint(checkpoint) -> bool:
    try:
        config = json.loads((Path(checkpoint) / "config.json").read_text())
    except Exception:
        return False
    return bool(config.get("quantization") or config.get("quantization_config"))


def _patch_quantized_knobs(inkling_adapter) -> None:
    """Disable bf16_linear_tile for quantized MLX Inkling checkpoints.

    nanoattention's inkling.json preset enables bf16_linear_tile=true for the
    BF16 dense projections of the official checkpoint, which produces
    NonFiniteLogits on mlx-community/Inkling-2-Mini-4bit.
    """
    orig_native_command = inkling_adapter.native_command

    def patched_native_command(binary, checkpoint, context, **kwargs):
        command = orig_native_command(binary, checkpoint, context, **kwargs)
        if _is_quantized_checkpoint(checkpoint):
            has_override = any(
                arg.startswith("bf16_linear_tile=")
                for i, arg in enumerate(command)
                if i > 0 and command[i - 1] == "--knob"
            )
            if not has_override:
                command = [*command, "--knob", "bf16_linear_tile=false"]
        return command

    inkling_adapter.native_command = patched_native_command


def stop_with_parent(parent: int) -> None:
    while os.getppid() == parent:
        time.sleep(0.5)
    os.kill(os.getpid(), signal.SIGTERM)


def main() -> None:
    parent = os.getppid()
    adapter_path = Path(sys.argv.pop(1)).resolve()
    sys.path.insert(0, str(adapter_path.parent))
    import inkling_adapter

    _patch_quantized_knobs(inkling_adapter)

    # A quick restart must be able to bind while prior connections are in TIME_WAIT.
    inkling_adapter.AdapterServer.allow_reuse_address = True
    threading.Thread(target=stop_with_parent, args=(parent,), daemon=True).start()
    inkling_adapter.main()


if __name__ == "__main__":
    main()
