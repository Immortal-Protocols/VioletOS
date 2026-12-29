# violet

The Rust bindings for VioletOS open apps: the `/dev/violet` devices, drawing, text, the keyboard and HTTPS. An open app is an ordinary Linux program for `aarch64-unknown-linux-musl`; this crate is linked into it statically.

On crates.io the package is `violet-os-sdk` and the library is `violet`:

```toml
[dependencies]
violet = { package = "violet-os-sdk", version = "0.1" }
```

```rust
use violet::device;
```

`violet::MIN_API_LEVEL` is the lowest API level of the system this version of the crate needs, and `violet::api_level()` asks the system for its own. Put the level your app needs in its manifest (`min-api: 1`); a system below it does not start the app.

Inside the VioletOS tree the same crate is the package `violet`, used by path. [tools/publish_sdk.py](../../../tools/publish_sdk.py) stages the copy that is published.

The crate follows semver and may break at a major version. Apps already built keep running, because the system's device ABI only grows. The full rules are in [SDK and runtime policies](https://github.com/Immortal-Protocols/VioletOS#sdk-and-runtime-policies).
