"""Allow `python3 -m tools.cap_verify` to invoke the verifier CLI directly."""
from __future__ import annotations

import sys

from .verify import main

if __name__ == "__main__":
    sys.exit(main())
