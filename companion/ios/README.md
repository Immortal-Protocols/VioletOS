# Violet Relay (iPhone)

**[Branch policy](../../docs/daily-releases.md)** — Keep `main` stable. Review the exact commit and dogfood results before cutting a release. Build VioletOS and companion releases only from the same reviewed `release/YYYY-MM-DD` branch and pinned commit. **@wonderdawg, @nskpaun and @Leanderlorenzo should stay on `main` for daily dogfooding** of both products. Everyone else should use a reviewed release branch or the installed release for everyday builds. Use topic branches for development and testing.

The companion app for VioletOS's phone relay. It joins the VioletOS network and accepts connections from VioletOS over an encrypted link. Each connection goes out over the iPhone's cellular data.

For Violet Shield monitoring and Home warnings, pair VioletOS with [Violet Agent for macOS](../mac/README.md).

On VioletOS, turn on **Phone Internet** in **Settings › Phone Link**. In Violet Relay, tap **Find Violet networks**, select the broadcast network, and enter the 20-character code from VioletOS. **Join by code** also works if you already have the code.

- **Encrypted network.** VioletOS hosts `VioletRelay-XXXX` with WPA2. The first four characters of the code are the XXXX; the other 16 are 80 secret bits, and the app makes the Wi-Fi password from them ([RelayPairing.swift](App/RelayPairing.swift)), so nobody types it. iOS lets an app give a network's name and password and read back how the joined network is secured; it does not let the app choose between WPA2 and WPA3. The app leaves a network of that name that has no password alone.
- **Moving over from 1.0.** VioletOS used to host an open network, `VioletRelayOpen-XXXX`, with a 12-character code. Violet Relay 2.0 never joins one: at its first start it removes the saved open networks and the old code, and asks for the new one. If it is given a 12-character code it says to update VioletOS. Violet Relay 1.0 does not see the new network and does not take the new code; update it.

- **Encrypted link.** Every connection on port 1081 starts with a Noise handshake (`Noise_NNpsk0_25519_ChaChaPoly_SHA256`) keyed by the pairing code; the code itself is never sent. Both sides show that they know it, and what follows is encrypted with keys made for that one connection, inside the Wi-Fi's own encryption ([RelayLink.swift](App/RelayLink.swift), [relay_link.c](../../targets/moto-g-pure/ip/relay_link.c)). There is no password login and no way in without the link. Inside it, the app speaks SOCKS5: CONNECT only, for IPv4, IPv6 and domain targets.
- **Versions.** If VioletOS or Violet Relay is too old for the link, or the codes differ, nothing is relayed, and the newer side says what to update. Neither falls back to an unencrypted connection.
- **Reach.** The app listens and advertises only while the iPhone holds VioletOS's lease, `192.168.77.2`, and only at that address on the Wi-Fi interface. On any other network, or when iOS reports another network's name, nothing listens.
- **Cellular only.** Outbound connections set `requiredInterfaceType = .cellular`.
- **Joining.** Relay watches for VioletOS’s Wi-Fi address and checks the network name when iOS makes it available. The status updates automatically when you return from Settings. **Reconnect** reuses the saved code. iOS saves the network and rejoins it by itself. If it does not join, **Copy Wi-Fi Password** gives the password for iPhone Wi-Fi Settings.
- **Status.** `Documents/status.json` is updated every 2 s, and the app logs under the subsystem `com.immortal.violet.relay`. Neither shows what VioletOS visits: hosts are private in the log and left out of the errors.

`./run.sh` builds and installs the app, then runs a UI test that accepts the Local Network and Wi-Fi prompts. Other modes:
- `./run.sh launch`: restart the app.
- `./run.sh status`: print `status.json`.
- `PAIRING_CODE=… ./run.sh join`: pair with VioletOS and join its network.
- `FORGET_SSID=… ./run.sh forget`: remove a saved network.

`services/usb-diagnostics/host/moto-relay` makes a pairing code and writes it to `build/relay-pairing.json`, which `./run.sh rejoin` reads.
