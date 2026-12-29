# Releases of violet-os-sdk

The versions published on crates.io, newest first. [tools/publish_sdk.py](../../../tools/publish_sdk.py) publishes the first one listed; the `version` in this folder's `Cargo.toml` is only the in-tree package's and does not change with a release.

## 0.1.1

- `violet::api_level()`: the system's API level (0 on a system from before API levels).
- `violet::MIN_API_LEVEL`: the lowest API level this version of the crate needs, 1.

## 0.1.0

- The first release: the crate as it is in the VioletOS tree.
