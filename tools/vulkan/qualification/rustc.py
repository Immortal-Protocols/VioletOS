#!/usr/bin/env python3
"""Compile host tests with the experimental Fogona runtime route enabled."""
import os
import sys

os.execvp(os.environ["QUALIFICATION_RUSTC"],
          [os.environ["QUALIFICATION_RUSTC"], "--cfg", "fogona_vulkan", *sys.argv[1:]])
