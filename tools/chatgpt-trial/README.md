# Violet Agent direct ChatGPT implementation

The standalone Agent and local voice are now part of standard AArch64 handset builds. See [Phone and Mac voice](../../docs/phone-voice.md) for the current setup and release assets. The build and prototype instructions below describe the earlier opt-in development workflow.


This opt-in developer image lets the built-in Agent connect to OpenAI over Wi-Fi using [Sign in with ChatGPT for open-source clients](https://developers.openai.com/siwc/token-sharing-open-source/sign-in). The phone remains the OAuth client. It needs the matching Violet Sign In browser installed once. It requires no Mac relay or developer API key for chat. An eligible ChatGPT account and permission to use the plan are required.

Use Settings → Agent → ChatGPT or your Mac → Continue with ChatGPT. With an existing Mac pairing the row reads Open Violet Agent. Always check the host shown in the separate browser before signing in. Cancel returns to Agent. In this trial the account is bound to one verified subject on this installation. Sign out clears local credentials and requests revocation. Reconnect using that same account. The Mac option starts the regular client for that Agent process. Restart Agent to return to the trial.

The trial keeps the current conversation in RAM, sending up to eight turns of context to [Responses](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference). New chat clears it. ChatGPT history is separate. The phone selects the first visible model offered by the plan. Opening an app needs an explicit tap on a matching Home title. The [preview limits](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations) exclude transcription. This branch adds direct web search and phone-owned Python project tools. ChatGPT can read the shipped Python API, inspect its saved project source and prepare an app for the Install button. Installation uses the same verified, disk-backed bundles as Mac-built apps. Updating a phone-owned project keeps its package name. Verified installs now save local Git history for exact Python source, title and permissions. Chat can list versions and prepare a Restore card. Approval reinstalls the selected exact version as the same package, retains saved app data and appends a new history commit. An approval is rejected if the current project or history head has changed. An unrelated installed app cannot be replaced. Rust/C compilation, Store source import and local voice remain incomplete.

## Build

Use a dedicated checkout with the usual VioletOS AArch64 toolchain and ARM64 Docker. Follow the board guide for the factory inputs, Wi-Fi tar and the temporary boot procedure. A first Ladybird build can take a long time. The browser script checks out a pinned port in its own directory, applies the trial changes and packages a chunked bundle. Use a fresh directory or one previously created by the script.

```sh
port="$PWD/build/violet-auth"
JOBS=10 tools/chatgpt-trial/build-browser.sh "$port"
bundle="$port/out/violet-auth.vbdl"
export VIOLET_AUTH_BROWSER_SHA256="$(python3 tools/chatgpt-trial/pin.py "$bundle")"
export VIOLET_CHATGPT_TRIAL=1 VIOLET_OPEN_LDSO=1
# Emulator only. Keep this patch out of both phone builds and the regular test images.
tools/chatgpt-trial/build-preview.sh "$bundle"
umask 077
make build/sel4/viewer
python3 tools/chatgpt-trial/run-preview.py --bundle "$bundle" --disk "$PWD/build/violet-chat.disk"

```

The default emulator exhausted its 384 MiB pool on the sign-in page. The optional AArch64 preview patch allocates another 512 MiB and increases the process manager’s capability table. It is for a private emulator checkout only. The build script restores the source files after building, and keeps this image in `build/direct-preview`. The dedicated launcher supplies its matching memory settings. The ChatGPT login page and keyboard worked with this larger pool. Account verification and live replies still require a user sign-in.

For the Moto G Play 2024 build in the same shell, supply the board guide's Wi-Fi archive.

```sh
python3 targets/moto-g-play-2024/build.py --wlan-firmware "$PWD/build/wlan-firmware-efs.tar"
```

After a temporary boot, with the owner's USB access enabled on the intended development handset only, use the board's `fogona-host` to install the exact bundle.

```sh
build/sel4/fogona/fogona-host --location "$LOCATION" "bundle-push=violet-auth:Violet Sign In" < "$bundle"
```

No credentials belong in the build, browser arguments, USB transfers or logs. Never copy a Mac token to the handset. The browser has only network access. Its digest covers the chunk hashes. Changing the bundle requires a new digest and OS build. Only the built-in Agent can bind the trial's port 1001 on loopback and only the pinned browser can connect. The Agent verifies the returned state, PKCE exchange, signed ID token, account binding and plan scopes. It keeps the registration and rotating credentials in Agent-owned storage under /data. Developer images and prototype browser builds need security review before use with sensitive accounts. Keep this trial out of releases.

## Clock and sign-in on the Moto G Play

The handset starts from the source commit time until it receives matching network time samples. LTE can load the login page while network time is still unavailable. When Wi-Fi joins, an unsynced phone now retries after the link settles, subject to the existing one-minute limit between queries. Check the time in Settings or the `time: synced=` line in the selected handset’s USB status. The counters are cumulative. A previous rejection can still appear after a good round.

The Agent checks ID-token times against the Date header of the fresh HTTPS token response, advancing it by elapsed monotonic time during verification. If the header is unavailable it requires a synced system clock. This does not change the system clock or the TLS certificate checks. Start sign-in from the Agent. The separate Violet Sign In tile needs an active login attempt. Avoid taking screenshots while anyone is entering credentials.

## Verification

```sh
make test-integration
cargo test --manifest-path apps/Cargo.toml -p agent -p violet -p home -p settings
cargo test --manifest-path apps/Cargo.toml -p agent standalone::auth::tests::public_endpoints -- --ignored
```

The last check connects to public endpoints without an account. For a handset check, confirm the running build, start at Settings, approve browser network access, sign in, send a short question and a follow-up, clear the chat, cancel a proposed app launch, then sign out. Confirm failure paths with a missing browser and cancelled consent. Automated checks cannot establish successful consent or a real reply.

### Direct native C proof

Direct chat now exposes `native_c_api` and `prepare_c_app` for one new single-file C app. It invokes the separate `native-tools` worker, verifies the returned AArch64 ELF and hash, and requires Install approval. Both preparation and approval refuse an existing package. The phone packages and installs the verified output; source remains in its bundle and Agent-owned native registry. On SGL3, Color Squares compiled through signed-in chat, launched from Home and swapped colors on touch. Native editing/history, Cargo/std Rust, multi-file builds and OS builds remain out of scope. See `PARITY.md` for caveats.

The same worker now also exposes `native_rust_api` and `prepare_rust_app` for new single-file `no_std` Rust apps. The fixed compiler emits an object and TinyCC/musl links it. Rust Colors passed the signed-in SGL3 compile/approve/install/Home-launch/touch path. Source remains in the installed bundle and separate native registry; native editing/history is not enabled.
