# Fogona Wi-Fi hardware diagnostic

This standalone RAM image exercises the Moto G Play 2024 radio before the
driver is integrated into VioletOS's seL4 Radio service. It boots the signed
Motorola modem and WLAN firmware, then exercises passive scan, station
association, the WPA2 four-way exchange and IPv4 provisioning. The hardware
trial found 11 access points, joined the selected WPA2 network, installed
both keys, acquired a DHCP lease and received a reply from the router.

The probe reads and validates the handset GPT before mirroring modem
storage into RAM. RMTFS writes target those in-memory copies. The fixed
WLAN DMA window is assigned to streams 0x1a0 and 0x1a1. Credentials are
supplied to the running probe over USB, with the PMK and fresh entropy
derived on the host. From first boot through key negotiation and packet
tests, the device trace reports counters and status codes.

Use the Fogona target's
[firmware extractor](../../targets/moto-g-play-2024/README.md#power-and-wi-fi)
to generate a local RETUS firmware tar. Build with the AArch64 Rust 1.91.1
target and Android NDK 28.2.13676358. The project's normal `make moto` build
downloads the hostap sources used by the WPA2 variant.

```sh
python3 spikes/fogona-wlan/build.py . build/moto-fogona/wlan-firmware.tar \
    build/moto-fogona/wlan-probe --wpa2
cc -O2 spikes/fogona-wlan/rfs-watch.c $(pkg-config --cflags --libs libusb-1.0) \
    -o spikes/fogona-wlan/rfs-watch
python3 spikes/fogona-wlan/fogona-watch.py build/moto-fogona/wlan-probe/boot.img \
    build/moto-fogona/wlan-probe/probe.log --station-profile /path/to/private/profile --authenticate
```

The profile is an owner-readable regular file with the network name on the
first line and its WPA2 passphrase or 64-digit hexadecimal PMK on the second.
Use build option `--station` and omit `--authenticate` to verify association
without key negotiation. Omit both options and the profile to run a passive
scan. The USB watcher verifies the device product and the successful
Android slot A before booting in RAM. The WPA2 mode uses the AP watchdog
during radio activity. The probe negotiates WPA2-PSK with CCMP and leaves
management-frame protection disabled.

The WPA2 image checks for the Fogona bootloader's observed load address of
`0x40000000`. The existing freestanding hostap port contains absolute
function references after static linking. Linking at that address lets the
supplicant call the loader's string routines.

Linux documents the Qualcomm copy-engine transport and firmware commands. [SNOC](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/snoc.c)
and [WMI](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi-tlv.c).
The Redmi Sapphire port provided a reference for firmware startup and data-path setup
on the same radio chip. [Redmi Sapphire WLAN port](https://github.com/nosqd/ios-sapphire/tree/sapphire#what-works-on-sapphire)
