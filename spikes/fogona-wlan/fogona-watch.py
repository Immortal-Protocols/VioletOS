"""Boot only the Fogona in RAM and collect its own USB diagnostics."""
import argparse
import hashlib
import secrets
import stat
import subprocess
import time
from pathlib import Path

here = Path(__file__).resolve().parent
target = "fogona"


def run(args, timeout=4, check=False):
    return subprocess.run(args, text=True, capture_output=True, timeout=timeout, check=check)


def android_property(serial, name):
    return run(["adb", "-s", serial, "shell", "getprop", name]).stdout.strip()


def fastboot_variable(serial, name):
    result = run(["fastboot", "-s", serial, "getvar", name])
    for line in (result.stderr + result.stdout).splitlines():
        prefix = f"{name}: "
        if line.startswith(prefix):
            return line[len(prefix):].strip()
    return None


def fastboot_fogona():
    matches = []
    for line in run(["fastboot", "devices"]).stdout.splitlines():
        cols = line.split()
        if len(cols) >= 2 and cols[1] == "fastboot" and fastboot_variable(cols[0], "product") == target:
            matches.append(cols[0])
    if len(matches) > 1:
        raise SystemExit("Multiple Fogona devices in fastboot")
    return next(iter(matches), None)


def android_fogona():
    matches = []
    for line in run(["adb", "devices"]).stdout.splitlines():
        cols = line.split()
        if len(cols) == 2 and cols[1] == "device" and android_property(cols[0], "ro.product.device") == target:
            matches.append(cols[0])
    if len(matches) > 1:
        raise SystemExit("Multiple Fogona devices in Android")
    return next(iter(matches), None)


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("image", type=Path, nargs="?")
parser.add_argument("log", type=Path, nargs="?")
parser.add_argument("--status", action="store_true")
parser.add_argument("--station-profile", type=Path)
parser.add_argument("--authenticate", action="store_true")
args = parser.parse_args()

if args.status:
    if serial := fastboot_fogona():
        print("Fogona fastboot", fastboot_variable(serial, "current-slot"),
              fastboot_variable(serial, "slot-successful:a"))
    elif serial := android_fogona():
        print("Fogona Android", android_property(serial, "ro.boot.slot_suffix"),
              android_property(serial, "sys.boot_completed"),
              android_property(serial, "ro.boot.bootreason"))
    else:
        print("No Fogona in Android or fastboot")
    raise SystemExit()

if not args.image or not args.image.is_file() or not args.log:
    parser.error("a RAM image and a log path are required")
if args.authenticate and not args.station_profile:
    parser.error("--authenticate requires --station-profile")
if args.station_profile:
    mode=args.station_profile.stat().st_mode
    if not stat.S_ISREG(mode) or mode & 0o077:
        raise SystemExit("The Wi-Fi profile requires a private regular file")


deadline = time.monotonic() + 180
reboot_requested = False
while time.monotonic() < deadline:
    if serial := fastboot_fogona():
        break
    if not reboot_requested and (serial := android_fogona()):
        if android_property(serial, "sys.boot_completed") == "1":
            if android_property(serial, "ro.boot.slot_suffix") != "_a":
                raise SystemExit("Fogona Android is not in slot A")
            run(["adb", "-s", serial, "reboot", "bootloader"], check=True)
            reboot_requested = True
    time.sleep(2)
else:
    raise SystemExit("No Fogona in fastboot before the deadline")

for key, expected in (("product", "fogona"), ("current-slot", "a"), ("slot-successful:a", "yes")):
    if fastboot_variable(serial, key) != expected:
        raise SystemExit(f"Fogona fastboot precondition failed for {key}")

result = run(["fastboot", "-s", serial, "boot", str(args.image)], timeout=60)
if result.returncode:
    raise SystemExit(result.stderr)
print("Fogona accepted RAM boot", flush=True)
if args.station_profile:
    subprocess.run([here / "rfs-watch", "join-profile", args.station_profile], check=True, timeout=30)
    print("Fogona received the saved network selection", flush=True)
    if args.authenticate:
        fields=args.station_profile.read_bytes().splitlines()
        if len(fields)!=2 or not 1<=len(fields[0])<=32 or not 8<=len(fields[1])<=64:
            raise SystemExit("Invalid Wi-Fi profile format")
        ssid, password=fields
        if len(password)==64:
            try:
                pmk=bytes.fromhex(password.decode("ascii"))
            except (UnicodeDecodeError, ValueError):
                raise SystemExit("Invalid Wi-Fi key format") from None
            if len(pmk)!=32:
                raise SystemExit("Invalid Wi-Fi key length")
        else:
            pmk=hashlib.pbkdf2_hmac("sha1",password,ssid,4096,dklen=32)
        subprocess.run([here / "rfs-watch", "join-secret"], input=pmk+secrets.token_bytes(96), check=True, timeout=30)
        print("Fogona received the temporary key material", flush=True)
with args.log.open("w") as log:
    result = subprocess.run([here / "rfs-watch", "monitor"], stdout=log, timeout=145 if args.authenticate else 100)
if result.returncode:
    raise SystemExit(f"Fogona USB monitor finished with status {result.returncode}")

lines = set(args.log.read_text().splitlines())
if args.authenticate:
    expected = {
        "wlan WPA2: key exchange complete and peer authorized 0x1",
        "wlan IP: DHCP lease obtained 0x1",
        "wlan IP: router answered over Wi-Fi 0x1",
    }
    if not expected <= lines:
        raise SystemExit("Fogona Wi-Fi did not complete WPA2, DHCP and the router exchange")
    print("Fogona completed WPA2, DHCP and the router exchange", flush=True)
elif args.station_profile:
    if "wlan join: association accepted 0x1" not in lines:
        raise SystemExit("Fogona station association did not complete")
    print("Fogona station association completed", flush=True)
else:
    prefix = "wlan RF: unique access points "
    counts = [int(line[len(prefix):], 16) for line in lines if line.startswith(prefix)]
    if not counts:
        raise SystemExit("Fogona scan did not complete")
    print(f"Fogona scan completed with {max(counts)} access points", flush=True)
