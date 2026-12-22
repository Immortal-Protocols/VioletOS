"""violet_gpu: Hardware-accelerated 3D GPU API for VioletOS Python games.

Speaks the canonical VioletOS 3D GPU ABI v1 (`/dev/violet/gpu`) through the
built-in `_violet_gpu` C extension when available, with automatic fallback to
a lightweight software/mock mode on macOS (`VIOLET_FAKE=1`) and non-GPU boards
so `./build NAME` checks and host tests work seamlessly.

Quick start:
    import violet_gpu as gpu

    g = gpu.Gpu()
    target = g.create_target(720, 1600, depth=True)
    vb = g.create_buffer(len(verts_bytes), gpu.BUF_VERTEX)
    g.upload_buffer(vb, 0, verts_bytes)

    p = gpu.Pass(clear_color=0xFF101422, clear_depth=1.0)
    p.viewport(0, 0, 720, 1600)
    p.pipeline(gpu.PIPE_LIT_MESH, gpu.STATE_DEPTH_TEST | gpu.STATE_DEPTH_WRITE | gpu.STATE_CULL_BACK)
    p.uniforms(mvp=mvp, model=model, light_dir=(0.4, 0.8, 0.4))
    p.bind_vb(vb, stride=gpu.LIT_VERTEX_STRIDE)
    p.draw(0, num_verts)
    fence, gpu_us = g.submit(target, p)
    g.present(target)
"""
from __future__ import annotations

import errno
import math
import os
import struct
import time

try:
    import _violet_gpu as _native
except ImportError:
    _native = None

ABI_VERSION = 1
PASS_MAGIC = 0x56334431  # "V3D1"

# Buffer usage flags
BUF_VERTEX = 1 << 0
BUF_INDEX = 1 << 1
BUF_DYNAMIC = 1 << 2

# Render target flags
TARGET_HAS_DEPTH = 1 << 0

# Pass clear flags
CLEAR_COLOR = 1 << 0
CLEAR_DEPTH = 1 << 1

# Built-in pipelines
PIPE_LIT_MESH = 0
PIPE_UNLIT_COLOR = 1
PIPE_HUD_2D = 2

LIT_VERTEX_STRIDE = 48
COLOR_VERTEX_STRIDE = 32
HUD_VERTEX_STRIDE = 32

# Pipeline state flags
STATE_DEPTH_TEST = 1 << 0
STATE_DEPTH_WRITE = 1 << 1
STATE_CULL_BACK = 1 << 2
STATE_CULL_FRONT = 1 << 3
STATE_BLEND_ALPHA = 1 << 4
STATE_BLEND_ADD = 1 << 5
STATE_DEPTH_LEQUAL = 1 << 6

# Sampler flags
SAMPLER_LINEAR = 1 << 0
SAMPLER_REPEAT = 1 << 1

# Index types
INDEX_U16 = 0
INDEX_U32 = 1

# Pass command tags
CMD_VIEWPORT = 1
CMD_SCISSOR = 2
CMD_PIPELINE = 3
CMD_UNIFORMS = 4
CMD_BIND_TEX = 5
CMD_BIND_VB = 6
CMD_BIND_IB = 7
CMD_DRAW = 8
CMD_DRAW_INDEXED = 9

MAX_PASS_STREAM = 65536

_PASS_HDR = struct.Struct("<IIIfI3I")
_CMD_RECT = struct.Struct("<HH4I")
_CMD_PIPE = struct.Struct("<HH3I")
_CMD_UNIF = struct.Struct("<HH16f16f4f4f4f4f4f")
_CMD_TEX = struct.Struct("<HH2I")
_CMD_VB = struct.Struct("<HH3I")
_CMD_IB = struct.Struct("<HH3I")
_CMD_DRAW = struct.Struct("<HH2I")
_CMD_DRAW_IDX = struct.Struct("<HHIIi")

_LIT_VTX = struct.Struct("<3f3f2f4f")
_COLOR_VTX = struct.Struct("<3ff4f")
_HUD_VTX = struct.Struct("<2f2f4f")


def pack_lit_vertices(vertices) -> bytes:
    """Pack iterable of (pos3, norm3, uv2, color4) tuples into 48-byte LitVertex bytes."""
    out = bytearray(len(vertices) * LIT_VERTEX_STRIDE)
    off = 0
    for pos, norm, uv, col in vertices:
        _LIT_VTX.pack_into(
            out, off,
            pos[0], pos[1], pos[2],
            norm[0], norm[1], norm[2],
            uv[0], uv[1],
            col[0], col[1], col[2], col[3],
        )
        off += LIT_VERTEX_STRIDE
    return bytes(out)


def pack_color_vertices(vertices) -> bytes:
    """Pack iterable of (pos3, color4) tuples into 32-byte ColorVertex bytes."""
    out = bytearray(len(vertices) * COLOR_VERTEX_STRIDE)
    off = 0
    for pos, col in vertices:
        _COLOR_VTX.pack_into(
            out, off,
            pos[0], pos[1], pos[2], 0.0,
            col[0], col[1], col[2], col[3],
        )
        off += COLOR_VERTEX_STRIDE
    return bytes(out)


def pack_hud_vertices(vertices) -> bytes:
    """Pack iterable of (pos2, uv2, color4) tuples into 32-byte HudVertex bytes."""
    out = bytearray(len(vertices) * HUD_VERTEX_STRIDE)
    off = 0
    for pos, uv, col in vertices:
        _HUD_VTX.pack_into(
            out, off,
            pos[0], pos[1],
            uv[0], uv[1],
            col[0], col[1], col[2], col[3],
        )
        off += HUD_VERTEX_STRIDE
    return bytes(out)


# ---- Column-major 4x4 matrix math (matches violet::gpu::Mat4) ----

def mat4_identity() -> list[float]:
    return [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]


def mat4_mul(a: list[float], b: list[float]) -> list[float]:
    out = [0.0] * 16
    for col in range(4):
        b0, b1, b2, b3 = b[col * 4 : col * 4 + 4]
        for row in range(4):
            out[col * 4 + row] = (
                a[row] * b0 + a[4 + row] * b1 + a[8 + row] * b2 + a[12 + row] * b3
            )
    return out


def mat4_translate(x: float, y: float, z: float) -> list[float]:
    m = mat4_identity()
    m[12], m[13], m[14] = float(x), float(y), float(z)
    return m


def mat4_scale(x: float, y: float, z: float) -> list[float]:
    return [
        float(x), 0.0, 0.0, 0.0,
        0.0, float(y), 0.0, 0.0,
        0.0, 0.0, float(z), 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]


def mat4_rotate_y(rad: float) -> list[float]:
    c, s = math.cos(rad), math.sin(rad)
    return [
        c, 0.0, -s, 0.0,
        0.0, 1.0, 0.0, 0.0,
        s, 0.0, c, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]


def mat4_rotate_x(rad: float) -> list[float]:
    c, s = math.cos(rad), math.sin(rad)
    return [
        1.0, 0.0, 0.0, 0.0,
        0.0, c, s, 0.0,
        0.0, -s, c, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]


def mat4_perspective(fov_y_rad: float, aspect: float, near: float, far: float) -> list[float]:
    """Right-handed perspective projection, OpenGL NDC Z [-1, 1], Y-down viewport (world +Y is up)."""
    f = 1.0 / math.tan(fov_y_rad * 0.5)
    nf = 1.0 / (near - far)
    return [
        f / aspect, 0.0, 0.0, 0.0,
        0.0, -f, 0.0, 0.0,
        0.0, 0.0, (far + near) * nf, -1.0,
        0.0, 0.0, 2.0 * far * near * nf, 0.0,
    ]


def mat4_ortho(left: float, right: float, bottom: float, top: float) -> list[float]:
    """2D orthographic projection mapping [left..right] x [top..bottom] to NDC [-1..1]."""
    rl = right - left
    bt = bottom - top
    return [
        2.0 / rl, 0.0, 0.0, 0.0,
        0.0, 2.0 / bt, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        -(right + left) / rl, -(bottom + top) / bt, 0.0, 1.0,
    ]


def mat4_look_at(eye, target, up=(0.0, 1.0, 0.0)) -> list[float]:
    fx, fy, fz = target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]
    fl = math.sqrt(fx * fx + fy * fy + fz * fz) or 1.0
    fx, fy, fz = fx / fl, fy / fl, fz / fl
    sx = fy * up[2] - fz * up[1]
    sy = fz * up[0] - fx * up[2]
    sz = fx * up[1] - fy * up[0]
    sl = math.sqrt(sx * sx + sy * sy + sz * sz) or 1.0
    sx, sy, sz = sx / sl, sy / sl, sz / sl
    ux = sy * fz - sz * fy
    uy = sz * fx - sx * fz
    uz = sx * fy - sy * fx
    return [
        sx, ux, -fx, 0.0,
        sy, uy, -fy, 0.0,
        sz, uz, -fz, 0.0,
        -(sx * eye[0] + sy * eye[1] + sz * eye[2]),
        -(ux * eye[0] + uy * eye[1] + uz * eye[2]),
        fx * eye[0] + fy * eye[1] + fz * eye[2],
        1.0,
    ]


class Pass:
    """Builds a 4-byte-aligned V3D1 TLV command stream (<= 64 KiB)."""

    def __init__(self, clear_color=None, clear_depth=None):
        flags = 0
        cc = 0
        cd = 1.0
        if clear_color is not None:
            flags |= CLEAR_COLOR
            cc = int(clear_color) & 0xFFFFFFFF
        if clear_depth is not None:
            flags |= CLEAR_DEPTH
            cd = float(clear_depth)
        self._buf = bytearray(_PASS_HDR.pack(PASS_MAGIC, flags, cc, cd, 0, 0, 0, 0))
        self._cmds = 0

    def _emit(self, chunk: bytes):
        if len(self._buf) + len(chunk) > MAX_PASS_STREAM:
            raise ValueError("Pass command stream exceeds 64 KiB limit")
        self._buf += chunk
        self._cmds += 1

    def viewport(self, x: int, y: int, w: int, h: int):
        self._emit(_CMD_RECT.pack(CMD_VIEWPORT, 20, x, y, w, h))

    def scissor(self, x: int, y: int, w: int, h: int):
        self._emit(_CMD_RECT.pack(CMD_SCISSOR, 20, x, y, w, h))

    def pipeline(self, pipe_id: int, state_flags: int):
        self._emit(_CMD_PIPE.pack(CMD_PIPELINE, 16, pipe_id, state_flags, 0))

    def uniforms(
        self,
        mvp=None,
        model=None,
        light_dir=(0.4, 0.8, 0.4, 0.0),
        light_color=(1.0, 0.96, 0.9, 0.0),
        ambient_color=(0.18, 0.2, 0.28, 1.0),
        fog_color=(0.06, 0.07, 0.12, 0.0),
        fog_params=(0.0, 0.0, 0.0, 0.0),
    ):
        mvp = mvp if mvp is not None else mat4_identity()
        model = model if model is not None else mat4_identity()
        ld = (light_dir[0], light_dir[1], light_dir[2], light_dir[3] if len(light_dir) > 3 else 0.0)
        lc = (light_color[0], light_color[1], light_color[2], light_color[3] if len(light_color) > 3 else 0.0)
        ac = (ambient_color[0], ambient_color[1], ambient_color[2], ambient_color[3] if len(ambient_color) > 3 else 1.0)
        fc = (fog_color[0], fog_color[1], fog_color[2], fog_color[3] if len(fog_color) > 3 else 0.0)
        fp = (fog_params[0], fog_params[1], fog_params[2] if len(fog_params) > 2 else 0.0, fog_params[3] if len(fog_params) > 3 else 0.0)
        self._emit(_CMD_UNIF.pack(CMD_UNIFORMS, 212, *mvp, *model, *ld, *lc, *ac, *fc, *fp))

    def bind_tex(self, tex_handle: int, sampler_flags: int = SAMPLER_LINEAR | SAMPLER_REPEAT):
        self._emit(_CMD_TEX.pack(CMD_BIND_TEX, 12, tex_handle, sampler_flags))

    def bind_vb(self, buf_handle: int, offset_bytes: int = 0, stride: int = LIT_VERTEX_STRIDE):
        self._emit(_CMD_VB.pack(CMD_BIND_VB, 16, buf_handle, offset_bytes, stride))

    def bind_ib(self, buf_handle: int, offset_bytes: int = 0, index_type: int = INDEX_U16):
        self._emit(_CMD_IB.pack(CMD_BIND_IB, 16, buf_handle, offset_bytes, index_type))

    def draw(self, first_vertex: int, vertex_count: int):
        self._emit(_CMD_DRAW.pack(CMD_DRAW, 12, first_vertex, vertex_count))

    def draw_indexed(self, first_index: int, index_count: int, base_vertex: int = 0):
        self._emit(_CMD_DRAW_IDX.pack(CMD_DRAW_INDEXED, 16, first_index, index_count, base_vertex))

    def to_bytes(self) -> bytes:
        struct.pack_into("<I", self._buf, 16, self._cmds)
        return bytes(self._buf)


class Gpu:
    """VioletOS 3D GPU client (Adreno 610 hardware or host/fallback stub)."""

    def __init__(self, require_hardware: bool = False):
        self._fd = None
        self._screen_fd = None
        self.is_hardware = False
        self._next_handle = 1
        self._passes = 0
        if _native is not None and os.environ.get("VIOLET_FAKE") != "1":
            try:
                fd = _native.open()
                try:
                    caps = _native.get_caps(fd)
                except OSError:
                    _native.close(fd)
                    raise
                if caps.get("abi_ver") == ABI_VERSION:
                    self._fd = fd
                    self.is_hardware = True
                    self.caps = caps
                    return
                _native.close(fd)
            except OSError:
                if require_hardware:
                    raise
        if require_hardware:
            raise OSError("/dev/violet/gpu hardware backend unavailable")
        self.caps = {
            "abi_ver": ABI_VERSION,
            "chip_id": 0,
            "max_tex_dim": 1024,
            "max_buf_bytes": 8 * 1024 * 1024,
            "pool_total_bytes": 0,
            "max_draws_per_pass": 512,
            "features": 0x1F,
        }

    def close(self):
        if self._screen_fd is not None:
            os.close(self._screen_fd)
            self._screen_fd = None
        fd = getattr(self, "_fd", None)
        if fd is not None and _native is not None:
            _native.close(fd)
            self._fd = None

    def __del__(self):
        self.close()

    def create_buffer(self, size: int, usage: int = BUF_VERTEX) -> int:
        if self.is_hardware:
            return _native.create_buf(self._fd, size, usage)
        h = self._next_handle
        self._next_handle += 1
        return h

    def upload_buffer(self, handle: int, dst_off: int, data):
        if self.is_hardware:
            _native.upload_buf(self._fd, handle, dst_off, data)

    def create_texture(self, width: int, height: int, flags: int = 0) -> tuple[int, int]:
        if self.is_hardware:
            return _native.create_tex(self._fd, width, height, flags)
        h = self._next_handle
        self._next_handle += 1
        return (h, width * 4)

    def upload_texture(self, handle: int, y: int, rows: int, src_stride: int, data):
        if self.is_hardware:
            _native.upload_tex(self._fd, handle, y, rows, src_stride, data)

    def create_target(self, width: int = 720, height: int = 1600, depth: bool = True) -> int:
        flags = TARGET_HAS_DEPTH if depth else 0
        if self.is_hardware:
            return _native.create_target(self._fd, width, height, flags)
        h = self._next_handle
        self._next_handle += 1
        return h

    def submit(self, target: int, pass_obj: Pass) -> tuple[int, int]:
        stream = pass_obj.to_bytes()
        if self.is_hardware:
            return _native.submit_pass(self._fd, target, stream)
        t0 = time.monotonic_ns()
        self._passes += 1
        dt_us = max(1, (time.monotonic_ns() - t0) // 1000)
        return (self._passes, dt_us)

    def present(self, target: int, y: int = 0, h: int = 0):
        if not self.is_hardware:
            return
        # The previous frame can still own the back buffer. Wait for the
        # panel once, then present the already rendered target again.
        try:
            _native.present(self._fd, target, y, h)
            return
        except BlockingIOError as exc:
            if exc.errno != errno.EAGAIN:
                raise
        import fcntl
        if self._screen_fd is None:
            self._screen_fd = os.open("/dev/violet/screen", os.O_RDWR)
        fcntl.ioctl(self._screen_fd, 0x5604, 0)  # SCREEN_IOC_WAIT_VSYNC
        _native.present(self._fd, target, y, h)

    def destroy(self, handle: int):
        if self.is_hardware:
            _native.destroy(self._fd, handle)

    def stats(self) -> dict:
        if self.is_hardware:
            return _native.get_stats(self._fd)
        return {
            "passes": self._passes,
            "draws": 0,
            "resets": 0,
            "faults": 0,
            "last_us": 0,
            "max_us": 0,
            "pool_used": 0,
            "pool_total": 0,
        }
