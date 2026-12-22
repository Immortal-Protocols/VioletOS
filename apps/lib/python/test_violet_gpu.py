"""Host unit tests for violet_gpu.py (ABI v1 wire layout, math, and Pass TLV encoding)."""
import errno
import math
import struct
import unittest
from unittest.mock import Mock, call, patch

import violet_gpu as gpu


class VioletGpuTests(unittest.TestCase):
    def test_present_waits_for_display_then_reuses_the_frame(self):
        native = Mock()
        native.open.return_value = 42
        native.get_caps.return_value = {"abi_ver": gpu.ABI_VERSION}
        busy = BlockingIOError(errno.EAGAIN, "busy")
        native.present.side_effect = [None, busy, None, busy, busy, OSError(errno.EIO, "fault")]
        with patch.object(gpu, "_native", native), patch.dict(gpu.os.environ, VIOLET_FAKE="0"), \
                patch("fcntl.ioctl") as wait, patch("os.open", return_value=43) as screen, patch("os.close") as close:
            g = gpu.Gpu(require_hardware=True)
            g.present(7)
            screen.assert_not_called()
            g.present(8, 72, 1528)
            self.assertEqual(native.present.call_args_list[-2:], [call(42, 8, 72, 1528)] * 2)
            wait.assert_called_once_with(43, 0x5604, 0)
            with self.assertRaises(BlockingIOError):
                g.present(9)
            with self.assertRaises(OSError) as error:
                g.present(10)
            self.assertEqual(error.exception.errno, errno.EIO)
            self.assertEqual(wait.call_count, 2)
            screen.assert_called_once()
            g.close()
            g.close()
            native.close.assert_called_once_with(42)
            close.assert_called_once_with(43)

    def test_struct_sizes_match_abi_v1(self):
        self.assertEqual(gpu._PASS_HDR.size, 32)
        self.assertEqual(gpu._CMD_RECT.size, 20)
        self.assertEqual(gpu._CMD_PIPE.size, 16)
        self.assertEqual(gpu._CMD_UNIF.size, 212)
        self.assertEqual(gpu._CMD_TEX.size, 12)
        self.assertEqual(gpu._CMD_VB.size, 16)
        self.assertEqual(gpu._CMD_IB.size, 16)
        self.assertEqual(gpu._CMD_DRAW.size, 12)
        self.assertEqual(gpu._CMD_DRAW_IDX.size, 16)
        self.assertEqual(gpu._LIT_VTX.size, 48)
        self.assertEqual(gpu._COLOR_VTX.size, 32)
        self.assertEqual(gpu._HUD_VTX.size, 32)

    def test_perspective_matches_opengl_ndc_z_and_y_down_viewport(self):
        proj = gpu.mat4_perspective(math.pi / 2.0, 1.0, 1.0, 10.0)

        def mul4(m, v):
            return [
                m[0] * v[0] + m[4] * v[1] + m[8] * v[2] + m[12] * v[3],
                m[1] * v[0] + m[5] * v[1] + m[9] * v[2] + m[13] * v[3],
                m[2] * v[0] + m[6] * v[1] + m[10] * v[2] + m[14] * v[3],
                m[3] * v[0] + m[7] * v[1] + m[11] * v[2] + m[15] * v[3],
            ]

        n = mul4(proj, (0.0, 0.0, -1.0, 1.0))
        self.assertAlmostEqual(n[2] / n[3], -1.0, places=5)
        f = mul4(proj, (0.0, 0.0, -10.0, 1.0))
        self.assertAlmostEqual(f[2] / f[3], 1.0, places=5)
        up = mul4(proj, (0.0, 1.0, -2.0, 1.0))
        self.assertLess(up[1] / up[3], 0.0)

    def test_pass_builder_and_mock_device_roundtrip(self):
        g = gpu.Gpu(require_hardware=False)
        self.assertFalse(g.is_hardware)
        tgt = g.create_target(720, 1600, depth=True)
        verts = gpu.pack_lit_vertices([
            ((0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (0.5, 0.0), (1.0, 0.0, 0.0, 1.0)),
            ((-1.0, -1.0, 0.0), (0.0, 0.0, 1.0), (0.0, 1.0), (0.0, 1.0, 0.0, 1.0)),
            ((1.0, -1.0, 0.0), (0.0, 0.0, 1.0), (1.0, 1.0), (0.0, 0.0, 1.0, 1.0)),
        ])
        self.assertEqual(len(verts), 3 * 48)
        vb = g.create_buffer(len(verts), gpu.BUF_VERTEX)
        g.upload_buffer(vb, 0, verts)

        p = gpu.Pass(clear_color=0xFF101218, clear_depth=1.0)
        p.viewport(0, 0, 720, 1600)
        p.pipeline(gpu.PIPE_LIT_MESH, gpu.STATE_DEPTH_TEST | gpu.STATE_DEPTH_WRITE)
        p.uniforms(mvp=gpu.mat4_identity(), model=gpu.mat4_identity())
        p.bind_vb(vb, stride=gpu.LIT_VERTEX_STRIDE)
        p.draw(0, 3)
        raw = p.to_bytes()

        magic, cflags, ccol, cdepth, cmd_count, _, _, _ = struct.unpack_from("<IIIfI3I", raw, 0)
        self.assertEqual(magic, gpu.PASS_MAGIC)
        self.assertEqual(cflags, gpu.CLEAR_COLOR | gpu.CLEAR_DEPTH)
        self.assertEqual(ccol, 0xFF101218)
        self.assertAlmostEqual(cdepth, 1.0)
        self.assertEqual(cmd_count, 5)
        self.assertEqual(len(raw), 32 + 20 + 16 + 212 + 16 + 12)

        fence, gpu_us = g.submit(tgt, p)
        self.assertEqual(fence, 1)
        self.assertGreaterEqual(gpu_us, 0)
        g.present(tgt)
        st = g.stats()
        self.assertEqual(st["passes"], 1)
        g.destroy(vb)
        g.destroy(tgt)


if __name__ == "__main__":
    unittest.main()
