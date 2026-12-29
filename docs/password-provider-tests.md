# Password provider checks

Use a disposable developer profile and fictional logins. The [API guide](password-providers.md) describes the roles and trust boundary. The two test apps install separately from the OS.

## Check the handoff

The Windows ARM64 emulator ran the merged VioletOS image with VioletPass `a3bd695` and VioletHue `531e6d6` from their respective `credential-manager-dev` branches. These steps use VioletHue’s native form renderer. The browser’s JavaScript engine has no credential bridge.

1. Set a test PIN in VioletPass. Cancel the default-manager prompt. Check that **Set as default password manager** remains available in VioletPass Settings. Retry and approve. Both Studio and Classic returned to the manager and showed the expected selection.
2. Open `violethue://passwords`. Enter a fictional login, tap **Try sign-in** and review the save in VioletPass. Reload, focus a field and tap the key above the keyboard. Picking the login filled both fields, kept the password masked and waited for a separate submit.
3. Edit the password. Cancel an update, reload and fill again. Repeat and approve. Only the approved update changed the saved value, and the account appeared once.
4. Lock VioletPass. Approve saving a second account, then try to fill. This manager queued the save while locked and required its PIN before listing either account. Canceling the picker left the fields empty.
5. Enable the browser in **Settings → Apps → Trusted browsers** in Studio or **Settings → Privacy → Trusted browsers** in Classic. Open a same-origin HTTPS login form. The native accounts stayed hidden. Use the keyboard’s **Save** button without submitting the form. Restart the emulator. The grants survived and the picker offered only the account for the exact website after unlock.
6. Leave the picker for Home. Returning to the caller ended the request with empty fields. Revoke browser trust. Website requests stopped at the browser and the native form still worked. Disabling the default manager stopped native fills too.

One web save stalled while the emulator reported `violetfs Io op 6` on commit. After reboot the previous records were intact and the new record was absent. Retrying the save and rebooting again verified persistence and fill. Six consecutive fill and update cycles then passed. A final reboot showed one web account and two native accounts. The cause of the initial I/O error remains open.

No live login was submitted. Handset testing and security review remain outstanding.

## Reproduce the platform checks

The Linux tests used Rust 1.91.1 and QEMU 11.1.4 with TCG. Use GNU Make to limit the smaller app set to the 32-bit test image.

```sh
make --eval='test-system32: export VIOLET_OPEN_SKIP := myviolet,missions,maps,chess,pixels,meld' test-local
```

Both upstream `d7a09d8` and the merged branch exceeded the 64 MiB QEMU update slot with the default 32-bit app set. The command above keeps Python for the filesystem probes. It leaves the ARM64 image, host tests and release configuration alone.

- The configured run passed all four targets. The host runner reported 324 suites passed and four with no runnable tests. The [policy tests](../runtime/open/credential_exchange.rs) cover identity changes, timeouts, device lock and stale replies. The [Settings test](../apps/open/settings/src/faceplate/rooms_tests.rs) checks search and independent switches when one app offers both roles.
- ARM64 passed the concurrent storage check. The Settings test checks the exact Ash status-band color used by [Display](../system/compositor/status_band.rs). The old test expected a different color on both branches.
- The 32-bit run booted both slots and retained the passcode across restart. The optional Go ABI probe had no toolchain.
