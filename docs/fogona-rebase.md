# Bringing the Fogona port forward

PR #59 carried 22 commits from base `143cb497` to `ed39e2ac`. In between, 145 commits reached main. The previous tested tip was `fbed663`. The most consequential changes moved responsibilities between processes while leaving several board-local call sites syntactically valid.

| Area | What changed on main | How Fogona caught up |
| --- | --- | --- |
| App memory and display | The process manager owns the app RAM pool. The Open Runtime draws into three surfaces and Display alone writes scanout. An old mapping would give the runtime scanout at the same VA as its first surface. | Grant the 128 and 256 MiB pools to the process manager. Allocate the 16 MiB of its surfaces at `0xd6000000` (surfaces at +0, +6 and +11 MiB), after the initfs window and before the first pool. Use the shared compositor setup and give Display the physical framebuffer. |
| Networking and packages | AArch64 now requires the network, Bluetooth and file bridges alongside the process manager. Radio still serves its rings, but the clients have moved. | Map socket pages to the network bridge and HCI pages to the Bluetooth service. Preserve the common file-bridge storage window, the expanded package ID checks and the Fogona AArch64 radio ABI 5. The package builder now distinguishes Fogona from QEMU while retaining the existing development signing domain. |
| Image capacity | With the new services, the factory catalog exceeded the old 1 MiB packaging limit. | Allow the handset-size catalog inside the 2 MiB root image and keep the final root-stack space check. The staged update windows still hold 1 MiB. A replacement catalog larger than that requires a full image update. |
| Persistent storage | The previous build stored a cipher-1 VioletFS volume. Main recognizes it and normally erases it before creating an encrypted volume. Main also commits pending writes on shutdown. | Keep main’s shutdown sync. Fogona returns `DATA NEEDS MIGRATION` for a recognized legacy volume. A host regression compares the whole disk before and after unlock. Existing files and saved networks require export from the previous image and restoration to encrypted storage before they are usable on the new image. The subsequent [offline migration](../targets/moto-g-play-2024/storage-migration.md) implements this conversion against a read-only backup. |
| Power, storage diagnostics and timing | Power now asks the backend for its starting operating point. Storage exposes eMMC card information. The supervisor records timekeeper progress on the G Pure. | Fogona keeps its boot clocks and reports no eMMC fields for its UFS device. Its USB worker and watchdog tick coexist with the G Pure's timekeeper instrumentation. |
| Test fixtures | Main raised the trusted display band to 72 rows, increased writeback pieces to 56 KiB and gave the G Pure display service a DSI backlight register page. Some fixtures retained the old geometry and disk size, and the board manifest omitted the mapping. | Derive test coordinates from the trusted band and size the test disk from the request budget. Record the existing DSI mapping in the G Pure manifest and follow the Music relay client to its new source file in the manifest test. The tests still check clipping, surface ownership, bounded writeback and board drift. |

The QEMU scripts initially tapped empty space on Home. Home now arranges apps in a four-column grid with a separate dock. Settings moved its back button and reordered its menu. Updating the scripted taps restored coverage of app launch, persistence and the trusted lock screen. The next Home layout change would be easier to test if the host harness could query the same hit regions that Home draws.

Two more main commits landed during verification. The first increased the G Pure per-app storage quota and changed when Open drives pending writes. Replaying it touched the same package-builder settings as Fogona WLAN. The final builder retains both board settings and the shared writeback change. The second added high-speed bulk transfers to the G Pure USB service and host tool. It replayed cleanly. Fogona uses its board-specific USB worker.

## Making the next port easier

1. **Start with resource ownership in the existing board descriptions.** Add Fogona to the board schema and describe physical ranges, alignment, cache attributes and the service allowed to map each range. Have the supervisor and host checker consume the same declarations. A surface overlapping scanout or WLAN DMA, or a socket page still owned by the Open Runtime, should fail during the host build.
2. **Let the system profile select services and the board select hardware.** Keep the AArch64 service graph, package verification and component startup shared. Give each board explicit choices for the radio ABI, signing domain, display backend, root-image budget and update-bank budget. The Fogona builder currently borrows QEMU and G Pure code. A new bridge should enter every applicable image through one service graph.
3. **Version the on-disk upgrade contract separately from the kernel image.** Keep previous-format disk fixtures with sentinel files and exercise upgrade, interrupted upgrade and rollback in host tests. An encrypted migration needs space for a second copy and a verified commit before reclaiming the old one. A preflight should report how much space is available and which formats the image can open.
4. **Integrate the board contracts before the hardware experiments finish.** Land the board description and backend interfaces in small changes. While a driver is under development, regularly build its full image against main in a clean directory. The pre-rebase QEMU kernel cache rejected the new seL4 patch set. Key generated source trees by the upstream revision and ordered patch hashes so an old build directory can be reused safely. Keep fast ownership and layout checks in the existing host suite. Reserve the handset for touch, persisted data, Settings scan and WPA2 join, real traffic and warm reboot. Record the exact commit and image digest with each hardware result.

The historical Settings join, HTTPS transfer and watchdog-free endurance run apply to the pre-rebase image. Repeating them on the existing handset requires converting its plaintext volume first. A successful cross-build alone cannot establish those results for the new image.

## Rebase verification

Both Fogona AArch64 configurations built with Home and Settings. Each factory catalog contained 15 records and all 15 signatures verified against its image's development key. These are the SHA-256 digests of the locally built images.

| Configuration | Boot image bytes | SHA-256 |
| --- | ---: | --- |
| WLAN firmware | 71,352,320 | `5a7bcf329738ccb52f579f33a8e61767eb792b66ef43de2ad8dc4ad6c17be2a3` |
| Diagnostic, without WLAN firmware | 12,525,568 | `82d0a3005c34ae6460619cf2429079e986c74b2994bda87842cb269c2cd8ec02` |

`VIOLET_OPEN_SKIP=ladybird make test-local` passed with Rust 1.91.1. It ran the host suite, the AArch64 system and CI boots, and the two-boot AArch32 system test. On QEMU, touch opened Settings, Wi-Fi scanning completed and the selected city survived a restart. The handset images were cross-built and signature-checked. The physical phone was not flashed or booted during the rebase.

## Rebasing onto main after #74 and #75

Main at `4f4deaa` added batched reads and writes to the shared Storage service. Fogona now validates the whole request against its data or app extent before passing sectors to UFS. It still resolves each sector through the logical partition map, including runs that cross physical extents. Both the upstream multi-block regression and the Fogona key-migration regression remain in the mount suite.

PR #75 supplied the shared display, storage and Home/Settings test fixes. The only remaining QEMU-specific change from this port moves the 32-bit system test’s Back tap below the trusted display band. The handset [migration and boot record](../targets/moto-g-play-2024/storage-migration.md#handset-verification-on-november-29-2026) identifies the earlier build tested on the phone. The WLAN image cross-built after #75 was 71,364,608 bytes and its 15 catalog signatures verified.
