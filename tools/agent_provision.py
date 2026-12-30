#!/usr/bin/env python3
"""Provision an offline Agent support kit through the sealed bundle installer.

Planning queries package seals. Applying installs only missing versions and never
removes prior package IDs. The caller supplies the manifest from the approved
signed OS image. No account data is read, copied, or initialized.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
from typing import Protocol

import agent_support as support

PACKAGE = re.compile(r"[a-z][a-z0-9_-]{0,11}\Z")
SERIAL = re.compile(r"[A-Za-z0-9_-]{1,80}\Z")


class Backend(Protocol):
    def digest(self, package: str) -> str | None: ...
    def push(self, package: str, title: str, path: Path) -> bool: ...


def _manifest(kit, expected=None):
    value = support.manifest(Path(kit) / "agent-support.json")
    if expected is not None:
        expected = support.validate(expected) if isinstance(expected, dict) else support.manifest(expected)
        if value != expected:
            raise ValueError("Offline kit differs from the signed OS support manifest")
    return value


def _digest(backend, package):
    value = backend.digest(package)
    if value is not None and (not isinstance(value, str) or not support.HEX.fullmatch(value)):
        raise ValueError("Installer returned an invalid sealed package identity")
    return value


def plan(kit, backend: Backend, expected=None):
    """Inspect only package identities. Existing exact versions need no payload."""
    value = _manifest(kit, expected)
    rows = []
    for row in value["packages"]:
        current = _digest(backend, row["package"])
        if current is not None:
            if current != row["metadata_sha256"]:
                raise ValueError("Versioned support package identity collision: " + row["package"])
            rows.append(dict(row, action="present", installed_package=row["package"]))
            continue
        legacy = _digest(backend, row["name"])
        allowed = [row["metadata_sha256"], *row.get("compatible_metadata_sha256", [])]
        if legacy in allowed:
            rows.append(dict(row, action="compatible", installed_package=row["name"]))
        else:
            rows.append(dict(row, action="install", installed_package=None))
    return {"schema": 1, "packages": rows, "installs": sum(row["action"] == "install" for row in rows)}


def _check_object(kit, row):
    path = support.object_path(kit, row)
    if support.bundle_identity(path) != {key: row[key] for key in ("bytes", "sha256", "metadata_sha256")}:
        raise ValueError("Offline support object differs from the signed OS: " + row["name"])
    return path


def _write_report(path, value):
    if path is None:
        return
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(path.suffix + ".partial")
    temp.write_text(json.dumps(value, indent=2) + "\n")
    temp.replace(path)


def install(kit, backend: Backend, *, expected, report=None):
    """Check every required local object before the first installer write."""
    if expected is None:
        raise ValueError("The signed OS support manifest is required")
    result = plan(kit, backend, expected)
    pending = [row for row in result["packages"] if row["action"] == "install"]
    paths = {row["package"]: _check_object(kit, row) for row in pending}
    receipt = {"schema": 1, "complete": False, "packages": [], "installed": 0,
               "manifest_sha256": hashlib.sha256(json.dumps(_manifest(kit, expected), sort_keys=True,
                                                            separators=(",", ":")).encode()).hexdigest()}
    _write_report(report, receipt)
    for row in result["packages"]:
        package = row["package"]
        if row["action"] != "install":
            actual = row["installed_package"]
            observed = _digest(backend, actual)
            allowed = [row["metadata_sha256"]] + (row.get("compatible_metadata_sha256", []) if actual == row["name"] else [])
            if observed not in allowed:
                raise ValueError("Support identity changed after planning: " + row["name"])
            receipt["packages"].append({"name": row["name"], "package": actual, "action": "kept"})
            _write_report(report, receipt)
            continue
        observed = _digest(backend, package)
        if observed is not None:
            if observed != row["metadata_sha256"]:
                raise ValueError("Versioned support package changed before installation")
            action = "kept"
        else:
            path = paths[package]
            if path.stat().st_size != row["bytes"]:
                raise ValueError("Offline support object changed before installation")
            if not backend.push(package, row["title"], path):
                _write_report(report, receipt)
                raise ValueError("Support transfer interrupted for " + row["name"] + ". Keep the kit and retry.")
            if _digest(backend, package) != row["metadata_sha256"]:
                _write_report(report, receipt)
                raise ValueError("Installer did not confirm the expected support package seal")
            receipt["installed"] += 1
            action = "installed"
        receipt["packages"].append({"name": row["name"], "package": package, "action": action})
        _write_report(report, receipt)
    receipt["complete"] = True
    _write_report(report, receipt)
    return receipt


class HostBackend:
    """Existing USB bundle transport bound to a serial and physical USB port."""
    def __init__(self, host, location, serial, run=subprocess.run):
        self.host = Path(host).resolve()
        if not self.host.is_file() or not SERIAL.fullmatch(serial):
            raise ValueError("Use an existing device host and the exact handset serial")
        try:
            number = int(location, 0)
        except (TypeError, ValueError):
            raise ValueError("Use an explicit USB location") from None
        if not 0 < number <= 0xffffffff:
            raise ValueError("Invalid USB location")
        self.location, self.serial, self.run = hex(number), serial, run

    def _host(self, *args, **kwargs):
        return self.run([str(self.host), "--location", self.location, *args],
                        stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=1800, check=True, **kwargs)

    def _bind(self):
        registry = self.run(["ioreg", "-p", "IOUSB", "-w0", "-l"], stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, text=True, check=True, timeout=30).stdout
        rows = [r for r in registry.split("+-o ")
                if re.search(r'"locationID" = ' + str(int(self.location, 0)) + r'\s', r)]
        if len(rows) != 1 or "VioletOS Fogona" not in rows[0]:
            raise ValueError("The selected Violet handset is not at that USB location")
        serials = re.findall(r'"USB Serial Number" = "([^"]+)"', rows[0])
        # Fogona advertises a shared USB descriptor. Only the boot log identifies that handset.
        if serials and serials != ["VIOLETFOGONA"]:
            if serials != [self.serial]:
                raise ValueError("The handset serial changed")
        else:
            log = self._host("log", text=True).stdout
            serials = set(re.findall(r"androidboot.serialno=([A-Za-z0-9_-]+)", log))
            if serials != {self.serial}:
                raise ValueError("Could not confirm the selected handset serial")
        status = self._host("status", text=True).stdout
        fields = {key: int(value, 16) for key, value in
                  re.findall(r"^(healthy|usb_access)\s+(0x[0-9a-f]+)", status, re.M)}
        if fields.get("healthy") != 1 or fields.get("usb_access") != 1:
            raise ValueError("The selected handset must be healthy with USB access enabled")

    def digest(self, package):
        if not PACKAGE.fullmatch(package):
            raise ValueError("Invalid support package ID")
        self._bind()
        reply = self._host("bundle-digest", package, text=True).stdout.strip()
        if reply == "error bundle not installed":
            return None
        match = re.fullmatch(r"ok ([a-f0-9]{64})", reply)
        if not match:
            raise ValueError("Device host did not return a sealed bundle identity")
        return match[1]

    def push(self, package, title, path):
        if not PACKAGE.fullmatch(package) or any(ord(c) < 32 for c in title):
            raise ValueError("Invalid support install details")
        self._bind()
        with Path(path).open("rb") as source:
            result = self._host("bundle-push=" + package + ":" + title, stdin=source, text=True)
        return "Installed bundle /apps/" + package + " (" in result.stdout


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--kit", type=Path, required=True)
    p.add_argument("--manifest", type=Path, required=True, help="support manifest extracted from the approved signed OS")
    p.add_argument("--host", type=Path, required=True)
    p.add_argument("--location", required=True)
    p.add_argument("--serial", required=True)
    p.add_argument("--report", type=Path)
    p.add_argument("--apply", action="store_true")
    args = p.parse_args()
    backend = HostBackend(args.host, args.location, args.serial)
    if args.apply:
        result = install(args.kit, backend, expected=args.manifest, report=args.report)
    else:
        result = plan(args.kit, backend, args.manifest)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit("Agent provisioning failed: " + str(error)) from None
