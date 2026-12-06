#!/usr/bin/env python3
"""Unit tests for tools/locomo_usb_sync.py (zero live USB device access)."""

from __future__ import annotations

import io
import json
import os
import plistlib
import re
import sqlite3
import stat
import struct
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from typing import Any, Dict, List, Optional, Set, Tuple
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import locomo_usb_sync as sync  # noqa: E402


UUID_1 = "591378d0-7a8b-4290-a9a3-581bd12d7325"
UUID_2 = "f8632987-016a-4d66-ba6d-c4690fce93cc"
UUID_3 = "d94eab5e-4fba-4a59-85b3-ae1b772b4689"
UUID_4 = "80e092f6-e6a2-464f-9a26-e0bae8d06609"


def make_test_db(
    lib_dir: Path,
    rows: List[Tuple[Any, ...]],
) -> None:
    lib_dir.mkdir(parents=True, exist_ok=True)
    (lib_dir / "generations").mkdir(exist_ok=True)
    db = lib_dir / "music.sqlite"
    conn = sqlite3.connect(db)
    conn.execute(
        """
        CREATE TABLE generation (
            id TEXT PRIMARY KEY,
            title TEXT,
            category_key TEXT,
            prompt TEXT NOT NULL,
            lyrics TEXT NOT NULL,
            duration REAL NOT NULL,
            created_at INTEGER NOT NULL,
            is_favorite INTEGER NOT NULL DEFAULT 0,
            is_played INTEGER NOT NULL DEFAULT 0,
            remake_source_track_id TEXT
        )
        """
    )
    conn.executemany(
        "INSERT INTO generation "
        "(id, title, category_key, prompt, lyrics, duration, is_favorite, is_played, remake_source_track_id, created_at) "
        "VALUES (?, ?, ?, '', '', ?, ?, ?, ?, ?)",
        rows,
    )
    conn.commit()
    conn.close()


def write_fake_ffmpeg(directory: Path, *, mode: str = "ok") -> Path:
    script = directory / "fake-ffmpeg"
    if mode == "ok":
        body = (
            "#!/usr/bin/env python3\n"
            "import sys\n"
            "out = sys.argv[-1]\n"
            "src = sys.argv[sys.argv.index('-i') + 1]\n"
            "bitrate = sys.argv[sys.argv.index('-b:a') + 1]\n"
            "data = open(src, 'rb').read()\n"
            "payload = (b'ID3' + bitrate.encode() + b':' + data).ljust(2048, b'\\x55')\n"
            "open(out, 'wb').write(payload)\n"
        )
    elif mode == "tiny":
        body = (
            "#!/usr/bin/env python3\n"
            "import sys\n"
            "open(sys.argv[-1], 'wb').write(b'ID3tiny')\n"
        )
    else:
        body = "#!/usr/bin/env python3\nimport sys\nsys.stderr.write('encode boom\\n')\nsys.exit(1)\n"
    script.write_text(body, encoding="utf-8")
    script.chmod(script.stat().st_mode | stat.S_IXUSR)
    return script


class FakeRawUsbOps:
    """Simulates handset USB install window (`usb-diagnostics` / `fogona` + `runtime/open`)."""

    def __init__(
        self,
        *,
        use_bulk: bool = True,
        bulk_max_packet: int = 512,
        initial_serial: int = 0,
        fail_at_offset: Optional[int] = None,
        stall_commit: bool = False,
        polls_before_done: int = 1,
    ):
        self.use_bulk = use_bulk
        self.bulk_max_packet = bulk_max_packet
        self.serial = initial_serial
        self.done = initial_serial
        self.result = 0
        self.fail_at_offset = fail_at_offset
        self.stall_commit = stall_commit
        self.polls_before_done = polls_before_done
        self._pending_polls = 0
        self.window = bytearray(65536)
        self.bulk_pos = 0
        self.bulk_transfers: List[bytes] = []
        self.control_writes: List[Tuple[int, int, int, bytes]] = []
        self.files: Dict[str, bytearray] = {}
        self.committed_files: Dict[str, bytes] = {}

    def control_out(self, request: int, value: int, index: int, data: bytes, timeout_ms: int) -> None:
        self.control_writes.append((request, value, index, data))
        if request == sync.USB_REQ_INSTALL_BULK_ARM:
            assert value == 0 and index == 0 and data == b""
            self.bulk_pos = 0
        elif request == sync.USB_REQ_INSTALL_DATA:
            at = value | (index << 16)
            assert (at & 0xFFF) == 0, f"unaligned 0x4a offset: {at}"
            assert 1 <= len(data) <= 4096
            assert at + len(data) <= 65536
            self.window[at : at + len(data)] = data
        elif request == sync.USB_REQ_INSTALL_COMMIT:
            assert 9 <= len(data) <= 200, f"bad commit size {len(data)}"
            offset, length = struct.unpack("<II", data[:8])
            name = data[8:].decode("utf-8")
            assert name.startswith("data/")
            rel = name[5:]
            self.serial = (self.serial + 1) & 0xFFFFFFFF
            if self.stall_commit:
                return
            self._pending_polls = self.polls_before_done
            if self.fail_at_offset is not None and offset == self.fail_at_offset:
                self.result = 1
                return
            self.result = 0
            if length == 0:
                assert offset > 0
                buf = self.files[rel]
                assert len(buf) == offset
                self.committed_files[rel] = bytes(buf)
            else:
                if offset == 0:
                    self.files[rel] = bytearray()
                buf = self.files[rel]
                assert len(buf) == offset
                buf.extend(self.window[:length])
        else:
            raise AssertionError(f"Unexpected control_out 0x{request:02x}")

    def control_in(self, request: int, value: int, index: int, length: int, timeout_ms: int) -> bytes:
        assert request == sync.USB_REQ_INSTALL_STATE and length == 12
        if self.done != self.serial and not self.stall_commit:
            if self._pending_polls <= 0:
                self.done = self.serial
            else:
                self._pending_polls -= 1
                if self._pending_polls == 0:
                    self.done = self.serial
        return struct.pack("<III", self.serial, self.done, self.result)

    def bulk_out(self, endpoint: int, data: bytes, timeout_ms: int) -> None:
        assert endpoint == sync.USB_EP_BULK_OUT
        self.bulk_transfers.append(data)
        if data:
            end = self.bulk_pos + len(data)
            assert end <= 65536
            self.window[self.bulk_pos : end] = data
            self.bulk_pos = end


class MockUsbTransport:
    def __init__(
        self,
        *,
        product: str = "VioletOS Diagnostics",
        port: str = "3-1.2",
        remote_ids: Optional[Set[str]] = None,
        fail_on_relpath: Optional[str] = None,
    ):
        self.device_info = sync.UsbDeviceInfo(product=product, port=port, location_id=0x03120000)
        self.pushed: List[Tuple[str, bytes]] = []
        self._remote_ids = remote_ids
        self._fail_on = fail_on_relpath
        self.closed = False

    def push_data(self, relpath: str, payload: bytes, on_progress=None) -> None:
        sync.validate_data_relpath(relpath)
        if self._fail_on and relpath == self._fail_on:
            raise sync.SyncError(f"Simulated USB failure on {relpath}")
        self.pushed.append((relpath, payload))
        if on_progress:
            on_progress(len(payload), len(payload))

    def remote_track_ids(self) -> Optional[Set[str]]:
        return self._remote_ids

    def close(self) -> None:
        self.closed = True


class TestLibrarySchemaAndReading(unittest.TestCase):
    def test_stations_match_rust_library_rs(self) -> None:
        library_rs = (ROOT / "apps" / "open" / "music" / "src" / "library.rs").read_text(encoding="utf-8")
        m = re.search(r"pub const STATIONS:\s*\[&str;\s*\d+\]\s*=\s*\[(.*?)\];", library_rs, re.S)
        self.assertIsNotNone(m, "STATIONS array not found in library.rs")
        rust_stations = tuple(re.findall(r'"([^"]+)"', m.group(1)))
        self.assertEqual(sync.STATIONS, rust_stations)

    def test_station_slug_mapping(self) -> None:
        for st in sync.STATIONS:
            slug = st.lower().replace(" ", "-")
            self.assertEqual(sync.station_from_category_key(f"existing/{slug}"), st)
        self.assertEqual(sync.station_from_category_key("existing/unknown-genre"), "Locomo Music")
        self.assertEqual(sync.station_from_category_key(None), "Locomo Music")

    def test_read_locomo_library_filtering_and_json_format(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            lib_dir = Path(td)
            long_title = "A" * 120
            make_test_db(
                lib_dir,
                [
                    (UUID_1.upper(), "C'est Cool", "existing/future-french-house", 180.0, 1, 1, None, 2000),
                    (UUID_2, None, "existing/cool-jazz", 90.5, 0, 0, UUID_1, 3000),
                    (UUID_3, long_title, "existing/weird", 60.0, 1, 0, "", 1000),
                    ("not-a-uuid", "Bad ID", "existing/house", 100.0, 1, 0, None, 4000),
                    (UUID_4, "Too Long", "existing/house", 601.0, 1, 0, None, 5000),
                ],
            )
            tracks = sync.read_locomo_library(lib_dir)
            self.assertEqual([t.id for t in tracks], [UUID_2, UUID_1, UUID_3])

            t_jazz, t_french, t_long = tracks
            self.assertEqual(t_jazz.title, "Untitled song")
            self.assertEqual(t_jazz.station, "Cool Jazz")
            self.assertEqual(t_jazz.duration_ms, 90500)
            self.assertFalse(t_jazz.favorite)
            self.assertTrue(t_jazz.remake)

            self.assertEqual(t_french.id, UUID_1)
            self.assertEqual(t_french.station, "Future French House")
            self.assertTrue(t_french.favorite)
            self.assertTrue(t_french.played)
            self.assertFalse(t_french.remake)

            self.assertEqual(len(t_long.title), 100)
            self.assertEqual(t_long.station, "Locomo Music")

            raw = sync.serialize_library_json(tracks)
            parsed = json.loads(raw.decode("utf-8"))
            self.assertEqual(len(parsed), 3)
            self.assertEqual(
                set(parsed[0].keys()),
                {"id", "title", "station", "duration_ms", "favorite", "played", "remake", "created_at"},
            )


class TestMp3TranscodingAndCache(unittest.TestCase):
    def test_encode_cache_hit_and_invalidation(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            src = root / f"{UUID_1}.m4a"
            src.write_bytes(b"fake-m4a-v1")
            cache = root / "cache"
            ffmpeg = write_fake_ffmpeg(root, mode="ok")

            path1, encoded1 = sync.ensure_mp3(src, UUID_1, cache_dir=cache, bitrate="192k", ffmpeg_path=str(ffmpeg))
            self.assertTrue(encoded1)
            self.assertEqual(path1, cache / f"{UUID_1}-192k.mp3")
            self.assertIn(b"192k:fake-m4a-v1", path1.read_bytes())

            # Second call hits cache without running ffmpeg.
            path2, encoded2 = sync.ensure_mp3(src, UUID_1, cache_dir=cache, bitrate="192k", ffmpeg_path="/nonexistent/ffmpeg")
            self.assertFalse(encoded2)
            self.assertEqual(path2, path1)

            # Updating source mtime invalidates cache and re-encodes.
            src.write_bytes(b"fake-m4a-v2")
            future_ns = path1.stat().st_mtime_ns + 5_000_000_000
            os.utime(src, ns=(future_ns, future_ns))
            path3, encoded3 = sync.ensure_mp3(src, UUID_1, cache_dir=cache, bitrate="192k", ffmpeg_path=str(ffmpeg))
            self.assertTrue(encoded3)
            self.assertIn(b"192k:fake-m4a-v2", path3.read_bytes())

    def test_source_mp3_passthrough_and_errors(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            mp3_src = root / f"{UUID_1}.mp3"
            mp3_src.write_bytes(b"ID3" + b"\x00" * 2048)
            out, encoded = sync.ensure_mp3(mp3_src, UUID_1, cache_dir=root / "c", ffmpeg_path="/nonexistent")
            self.assertFalse(encoded)
            self.assertEqual(out, mp3_src)

            m4a_src = root / f"{UUID_2}.m4a"
            m4a_src.write_bytes(b"data")
            bad_ff = write_fake_ffmpeg(root, mode="fail")
            with self.assertRaises(sync.SyncError):
                sync.ensure_mp3(m4a_src, UUID_2, cache_dir=root / "c", ffmpeg_path=str(bad_ff))

            tiny_ff = write_fake_ffmpeg(root, mode="tiny")
            with self.assertRaises(sync.SyncError):
                sync.ensure_mp3(m4a_src, UUID_2, cache_dir=root / "c", ffmpeg_path=str(tiny_ff))


class TestUsbWireProtocol(unittest.TestCase):
    def test_bulk_multi_block_and_exact_512_zlp(self) -> None:
        # 65536 (full block -> NO ZLP) + 1024 (short block, multiple of 512 -> ZLP!)
        payload = bytes((i * 31) & 0xFF for i in range(65536 + 1024))
        ops = FakeRawUsbOps(use_bulk=True, bulk_max_packet=512)
        progress: List[Tuple[int, int]] = []
        sync.stream_data_push(
            ops,
            f"music/tracks/{UUID_1}.mp3",
            payload,
            sleep_fn=lambda _: None,
            on_progress=lambda done, total: progress.append((done, total)),
        )
        self.assertEqual(ops.committed_files[f"music/tracks/{UUID_1}.mp3"], payload)
        self.assertEqual([len(x) for x in ops.bulk_transfers], [65536, 1024, 0])
        self.assertEqual(progress, [(65536, 66560), (66560, 66560)])

    def test_bulk_non_multiple_no_zlp_and_full_speed_64_zlp(self) -> None:
        # 513 bytes in HS (512B max packet): NO ZLP needed
        payload = b"x" * 513
        ops_hs = FakeRawUsbOps(use_bulk=True, bulk_max_packet=512)
        sync.stream_data_push(ops_hs, "music/library.json", payload, sleep_fn=lambda _: None)
        self.assertEqual([len(x) for x in ops_hs.bulk_transfers], [513])
        self.assertEqual(ops_hs.committed_files["music/library.json"], payload)

        # 128 bytes in FS (64B max packet): ZLP required
        payload_fs = b"y" * 128
        ops_fs = FakeRawUsbOps(use_bulk=True, bulk_max_packet=64)
        sync.stream_data_push(ops_fs, "music/library.json", payload_fs, sleep_fn=lambda _: None)
        self.assertEqual([len(x) for x in ops_fs.bulk_transfers], [128, 0])
        self.assertEqual(ops_fs.committed_files["music/library.json"], payload_fs)

    def test_control_fallback_4k_page_aligned(self) -> None:
        payload = bytes((i * 7) & 0xFF for i in range(9000))
        ops = FakeRawUsbOps(use_bulk=False)
        sync.stream_data_push(ops, "music/library.json", payload, sleep_fn=lambda _: None)
        self.assertEqual(ops.committed_files["music/library.json"], payload)
        self.assertEqual(ops.bulk_transfers, [])
        data_writes = [(v | (idx << 16), len(d)) for req, v, idx, d in ops.control_writes if req == sync.USB_REQ_INSTALL_DATA]
        self.assertEqual(data_writes, [(0, 4096), (4096, 4096), (8192, 808)])

    def test_serial_wraparound_refusal_and_timeout(self) -> None:
        ops = FakeRawUsbOps(use_bulk=True, initial_serial=0xFFFFFFFF)
        sync.stream_data_push(ops, "music/library.json", b"[]", sleep_fn=lambda _: None)
        self.assertEqual(ops.committed_files["music/library.json"], b"[]")

        ops_refuse = FakeRawUsbOps(use_bulk=True, fail_at_offset=0)
        with self.assertRaises(sync.SyncError):
            sync.stream_data_push(ops_refuse, "music/library.json", b"[]", sleep_fn=lambda _: None)

        ops_timeout = FakeRawUsbOps(use_bulk=True, stall_commit=True)
        with self.assertRaises(sync.SyncError):
            sync.stream_data_push(
                ops_timeout,
                "music/library.json",
                b"[]",
                sleep_fn=lambda _: None,
                max_poll_tries=5,
            )

    def test_path_and_empty_payload_validation(self) -> None:
        ops = FakeRawUsbOps()
        with self.assertRaises(ValueError):
            sync.stream_data_push(ops, "music/library.json", b"")
        for bad in ("", "/music/a", ".hidden", "music/../a", "music//a", "a/" + "x" * 200):
            with self.assertRaises(ValueError):
                sync.validate_data_relpath(bad)


class TestSyncLibraryEndToEnd(unittest.TestCase):
    def _setup_fixture(self, root: Path) -> Tuple[Path, Path, Path]:
        lib_dir = root / "locomo"
        cache_dir = root / "cache"
        ffmpeg = write_fake_ffmpeg(root, mode="ok")
        make_test_db(
            lib_dir,
            [
                (UUID_1, "Fav One", "existing/cool-jazz", 120.0, 1, 1, None, 3000),
                (UUID_2, "Non Fav", "existing/house", 150.0, 0, 0, None, 2000),
                (UUID_3, "Fav Two", "existing/techno", 180.0, 1, 0, None, 1000),
                (UUID_4, "Fav Missing Audio", "existing/boom-bap", 90.0, 1, 0, None, 500),
            ],
        )
        (lib_dir / "generations" / f"{UUID_1}.m4a").write_bytes(b"audio-1")
        (lib_dir / "generations" / f"{UUID_2}.m4a").write_bytes(b"audio-2")
        (lib_dir / "generations" / f"{UUID_3}.m4a").write_bytes(b"audio-3")
        return lib_dir, cache_dir, ffmpeg

    def test_favorites_sync_repeat_skip_and_force(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            lib_dir, cache_dir, ffmpeg = self._setup_fixture(Path(td))
            tr = MockUsbTransport()

            res1 = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                favorites_only=True,
                ffmpeg_path=str(ffmpeg),
                transport=tr,
            )
            self.assertEqual(res1.mode, "favorites")
            self.assertEqual(res1.pushed_ids, [UUID_1, UUID_3])
            self.assertEqual(res1.skipped_ids, [])
            self.assertEqual(res1.missing_ids, [UUID_4])
            self.assertEqual(res1.encoded_tracks, 2)
            self.assertEqual(res1.index_tracks, 4)
            # Tracks must be pushed before library.json
            self.assertEqual(
                [p for p, _ in tr.pushed],
                [f"music/tracks/{UUID_1}.mp3", f"music/tracks/{UUID_3}.mp3", "music/library.json"],
            )
            idx_json = json.loads(tr.pushed[-1][1].decode("utf-8"))
            self.assertEqual([t["id"] for t in idx_json], [UUID_1, UUID_2, UUID_3, UUID_4])

            # Second run skips both already-pushed favorites and only pushes library.json.
            tr2 = MockUsbTransport()
            res2 = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                favorites_only=True,
                ffmpeg_path=str(ffmpeg),
                transport=tr2,
            )
            self.assertEqual(res2.pushed_ids, [])
            self.assertEqual(res2.skipped_ids, [UUID_1, UUID_3])
            self.assertEqual([p for p, _ in tr2.pushed], ["music/library.json"])

            # --dry-run resolves the single synced device automatically and reports skips.
            dry_after = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                favorites_only=True,
                dry_run=True,
                transport=None,
            )
            self.assertEqual(dry_after.device, "VioletOS Diagnostics:3-1.2")
            self.assertEqual(dry_after.skipped_ids, [UUID_1, UUID_3])
            self.assertEqual(dry_after.pushed_ids, [])

            # --force re-pushes tracks (still hitting MP3 cache -> 0 re-encodes).
            tr3 = MockUsbTransport()
            res3 = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                favorites_only=True,
                force=True,
                ffmpeg_path=str(ffmpeg),
                transport=tr3,
            )
            self.assertEqual(res3.pushed_ids, [UUID_1, UUID_3])
            self.assertEqual(res3.encoded_tracks, 0)

    def test_all_mode_and_only_synced_index(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            lib_dir, cache_dir, ffmpeg = self._setup_fixture(Path(td))
            tr = MockUsbTransport()
            res = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                favorites_only=False,
                only_synced_index=True,
                ffmpeg_path=str(ffmpeg),
                transport=tr,
            )
            self.assertEqual(res.pushed_ids, [UUID_1, UUID_2, UUID_3])
            self.assertEqual(res.missing_ids, [UUID_4])
            self.assertEqual(res.index_tracks, 3)
            idx_json = json.loads(tr.pushed[-1][1].decode("utf-8"))
            self.assertEqual([t["id"] for t in idx_json], [UUID_1, UUID_2, UUID_3])

    def test_dry_run_touches_nothing(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            lib_dir, cache_dir, _ = self._setup_fixture(Path(td))
            state_file = Path(td) / "state.json"
            res = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                state_file=state_file,
                favorites_only=True,
                dry_run=True,
                ffmpeg_path="/nonexistent/ffmpeg",
                transport=None,
            )
            self.assertTrue(res.dry_run)
            self.assertEqual(res.pushed_ids, [UUID_1, UUID_3])
            self.assertEqual(res.encoded_tracks, 2)
            self.assertFalse(cache_dir.exists())
            self.assertFalse(state_file.exists())

    def test_mid_sync_failure_preserves_partial_progress(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            lib_dir, cache_dir, ffmpeg = self._setup_fixture(Path(td))
            tr = MockUsbTransport(fail_on_relpath=f"music/tracks/{UUID_3}.mp3")
            with self.assertRaises(sync.SyncError):
                sync.sync_library(
                    library_dir=lib_dir,
                    cache_dir=cache_dir,
                    favorites_only=True,
                    ffmpeg_path=str(ffmpeg),
                    transport=tr,
                )
            # Retry skips UUID_1 (already saved before failure) and pushes UUID_3 + library.json.
            tr_retry = MockUsbTransport()
            res = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                favorites_only=True,
                ffmpeg_path=str(ffmpeg),
                transport=tr_retry,
            )
            self.assertEqual(res.skipped_ids, [UUID_1])
            self.assertEqual(res.pushed_ids, [UUID_3])
            self.assertEqual(
                [p for p, _ in tr_retry.pushed],
                [f"music/tracks/{UUID_3}.mp3", "music/library.json"],
            )

    def test_remote_track_ids_overrides_local_state(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            lib_dir, cache_dir, ffmpeg = self._setup_fixture(Path(td))
            tr = MockUsbTransport(remote_ids={UUID_1})
            res = sync.sync_library(
                library_dir=lib_dir,
                cache_dir=cache_dir,
                favorites_only=True,
                ffmpeg_path=str(ffmpeg),
                transport=tr,
            )
            self.assertEqual(res.skipped_ids, [UUID_1])
            self.assertEqual(res.pushed_ids, [UUID_3])


class TestSubprocessTransportsAndCli(unittest.TestCase):
    def test_moto_package_and_fogona_host_transports(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            log_file = root / "invocations.jsonl"
            mock_bin = root / "mock-usb-bin"
            mock_bin.write_text(
                "#!/usr/bin/env python3\n"
                "import json, os, sys\n"
                "rec = {'argv': sys.argv[1:], 'port': os.environ.get('VIOLET_USB_PORT', ''), 'data': sys.stdin.buffer.read().decode('latin1')}\n"
                f"open({str(log_file)!r}, 'a').write(json.dumps(rec) + '\\n')\n",
                encoding="utf-8",
            )
            mock_bin.chmod(mock_bin.stat().st_mode | stat.S_IXUSR)

            mp = sync.MotoPackageTransport(mock_bin, device_selector="3-1.2")
            mp.push_data("music/library.json", b"[1,2]")
            fh = sync.FogonaHostTransport(mock_bin, device_selector="0x04100000")
            fh.push_data("music/tracks/test.mp3", b"MP3DATA")
            # Port syntax ("5-1") normalizes to locationID ("0x05100000") for fogona-host.
            fh_port = sync.FogonaHostTransport(mock_bin, device_selector="5-1")
            fh_port.push_data("music/library.json", b"[]")

            records = [json.loads(line) for line in log_file.read_text().splitlines()]
            self.assertEqual(records[0], {"argv": ["data-push=music/library.json"], "port": "3-1.2", "data": "[1,2]"})
            self.assertEqual(
                records[1],
                {"argv": ["--location", "0x04100000", "data-push=music/tracks/test.mp3"], "port": "", "data": "MP3DATA"},
            )
            self.assertEqual(
                records[2],
                {"argv": ["--location", "0x05100000", "data-push=music/library.json"], "port": "", "data": "[]"},
            )

    def test_ioreg_plist_parsing_and_auto_transport_selection(self) -> None:
        sample_tree = [
            {
                "IORegistryEntryName": "Root",
                "IORegistryEntryChildren": [
                    {
                        "IORegistryEntryName": "AppleT8122USBXHCI@04000000",
                        "locationID": 0x04000000,
                        "IORegistryEntryChildren": [
                            {
                                "IORegistryEntryName": "VioletOS Fogona@04100000",
                                "USB Product Name": "VioletOS Fogona",
                                "idVendor": 0x1209,
                                "idProduct": 0x0001,
                                "locationID": 0x04100000,
                            }
                        ],
                    },
                    {
                        "IORegistryEntryName": "AppleT8122USBXHCI@05000000",
                        "locationID": 0x05000000,
                        "IORegistryEntryChildren": [
                            {
                                "IORegistryEntryName": "VioletOS Fogona@05100000",
                                "USB Product Name": "VioletOS Fogona",
                                "idVendor": 0x1209,
                                "idProduct": 0x0001,
                                "locationID": 0x05100000,
                            },
                            {
                                "IORegistryEntryName": "Studio Display@20140000",
                                "USB Product Name": "Studio Display",
                                "idVendor": 0x05AC,
                                "idProduct": 0x1114,
                                "locationID": 0x20140000,
                            },
                        ],
                    },
                ],
            }
        ]
        devs = sync.parse_ioreg_usb_plist(plistlib.dumps(sample_tree))
        self.assertEqual(len(devs), 2)
        self.assertEqual(devs[0].to_dict(), {"product": "VioletOS Fogona", "port": "4-1", "location": "0x04100000", "bus": 4})
        self.assertEqual(devs[1].to_dict(), {"product": "VioletOS Fogona", "port": "5-1", "location": "0x05100000", "bus": 5})

        self.assertEqual(sync.decode_usb_location(0x20140000), (32, "32-1.4"))
        self.assertEqual(sync.parse_selector_to_location_hex("4-1"), "0x04100000")
        self.assertEqual(sync.parse_selector_to_location_hex("0x05100000"), "0x05100000")

        with tempfile.TemporaryDirectory() as td:
            fake_fh = Path(td) / "fogona-host"
            fake_fh.write_bytes(b"#!/bin/sh\n# data-push=RELPATH\n")
            fake_fh.chmod(fake_fh.stat().st_mode | stat.S_IXUSR)

            with mock.patch.object(sync, "find_libusb_library", return_value=None), mock.patch.object(
                sync, "list_usb_devices", return_value=devs
            ), mock.patch.object(sync, "ensure_fogona_host", return_value=fake_fh):
                # Multiple attached Fogonas without --device must fail with clear ambiguity error.
                with self.assertRaises(sync.SyncError) as ctx:
                    sync.open_transport("auto")
                self.assertIn("0x04100000", str(ctx.exception))
                self.assertIn("0x05100000", str(ctx.exception))

                # Selecting by locationID or port picks FogonaHostTransport with exact device_info.
                tr = sync.open_transport("auto", device_selector="0x05100000")
                self.assertIsInstance(tr, sync.FogonaHostTransport)
                self.assertEqual(tr.location, "0x05100000")
                self.assertEqual(tr.device_info.port, "5-1")

                tr_by_port = sync.open_transport("auto", device_selector="4-1")
                self.assertIsInstance(tr_by_port, sync.FogonaHostTransport)
                self.assertEqual(tr_by_port.location, "0x04100000")

    def test_device_location_and_selector_matching(self) -> None:
        port, loc = sync.format_usb_location(4, [1, 2])
        self.assertEqual(port, "4-1.2")
        self.assertEqual(loc, 0x04120000)
        dev = sync.UsbDeviceInfo(product="VioletOS Fogona", port=port, location_id=loc, bus=4)
        self.assertTrue(sync.matches_device_selector(dev, None))
        self.assertTrue(sync.matches_device_selector(dev, "4-1.2"))
        self.assertTrue(sync.matches_device_selector(dev, "0x04120000"))
        self.assertTrue(sync.matches_device_selector(dev, "fogona"))
        self.assertFalse(sync.matches_device_selector(dev, "3-1.1"))
        self.assertFalse(sync.matches_device_selector(dev, "diagnostics"))

    def test_cli_dry_run_json_and_progress_json(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            lib_dir = root / "locomo"
            make_test_db(
                lib_dir,
                [(UUID_1, "Track One", "existing/house", 100.0, 1, 0, None, 1000)],
            )
            (lib_dir / "generations" / f"{UUID_1}.m4a").write_bytes(b"m4a")

            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = sync.main(
                    ["--favorites", "--dry-run", "--library", str(lib_dir), "--cache-dir", str(root / "c"), "--json"]
                )
            self.assertEqual(rc, 0)
            out = json.loads(buf.getvalue())
            self.assertTrue(out["dry_run"])
            self.assertEqual(out["pushed_tracks"], 1)

            buf2 = io.StringIO()
            with redirect_stdout(buf2):
                rc2 = sync.main(
                    ["--all", "--dry-run", "--library", str(lib_dir), "--cache-dir", str(root / "c"), "--progress-json"]
                )
            self.assertEqual(rc2, 0)
            events = [json.loads(line)["event"] for line in buf2.getvalue().splitlines()]
            self.assertEqual(events, ["start", "plan_push", "index", "done"])


if __name__ == "__main__":
    unittest.main()
