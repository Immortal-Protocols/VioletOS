"""Bytecode compatibility and Preview's source fallback, on the host."""
import io
import json
import os
import shutil
import struct
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_initfs
import build_python
import build_python_package as pkg

MAGIC_SOURCE = "MAGIC_NUMBER = (3531).to_bytes(2, 'little') + b'\\r\\n'\n"


class PythonBytecode(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.lib = self.root / 'lib/python3.12'
        (self.lib / 'importlib').mkdir(parents=True)
        (self.lib / 'importlib/_bootstrap_external.py').write_text(MAGIC_SOURCE)
        (self.lib / 'sample.py').write_text('value = 42\n')

    def test_rejects_incompatible_or_unreadable_compilers_before_compiling(self):
        good = dict(implementation='cpython', version=[3, 12], magic='cb0d0d0a')
        variants = [dict(good, version=[3, 13]), dict(good, implementation='pypy'),
                    dict(good, magic='00000000'), [], 'not json']
        for variant in variants:
            with self.subTest(variant=variant):
                result = subprocess.CompletedProcess([], 0, json.dumps(variant), '')
                with mock.patch.object(pkg.subprocess, 'run', return_value=result) as run:
                    with self.assertRaisesRegex(SystemExit, 'incompatible compiler'):
                        pkg.stdlib_zip(self.root)
                    self.assertEqual(run.call_count, 1)

    def test_requires_known_target_format(self):
        (self.lib / 'importlib/_bootstrap_external.py').write_text('MAGIC_NUMBER = unknown()\n')
        with mock.patch.object(pkg.subprocess, 'run') as run:
            with self.assertRaisesRegex(SystemExit, 'target Python bytecode format'):
                pkg.stdlib_zip(self.root)
            run.assert_not_called()

    def test_preview_adds_archive_without_removing_source_fallback_or_editable_api(self):
        files = {'bin/python3': (b'elf', 0o100755),
                 'lib/python3.12/turtle.py': (b'fallback', 0o100644),
                 'lib/python3.12/violet.py': (b'editable', 0o100644)}
        old = files.copy()
        with mock.patch.object(pkg, 'stdlib_zip', return_value=b'zip') as pack:
            build_initfs.include_python_bytecode(files, self.root)
            pack.assert_called_once_with(self.root, preview=True)
        self.assertEqual(files.pop('lib/python312.zip'), (b'zip', 0o100644))
        self.assertEqual(files, old)

    def test_phone_font_keeps_every_size_and_a_font_of_each_letter(self):
        import font_trim
        face, letter = struct.pack("<BBHhhH", 1, 0, 40, 30, -8, 2), "<IfhhHHI"
        letters = (ord("A"), 20.5, 1, -2, 2, 3), (ord("b"), 18.0, 0, 0, 1, 2)
        atlas = (b"VFNT\1\0" + face + struct.pack(letter, *letters[0], 0) + struct.pack(letter, *letters[1], 6)
                 + bytes(range(8)))
        out = pkg.phone_font(atlas)
        table = b"VFNP\1\0" + face + b"".join(struct.pack(letter, *one, 0) for one in letters)
        self.assertTrue(out.startswith(table))
        rest = out[len(table):]
        for name in ("Regular", "Bold"):
            self.assertEqual(struct.unpack_from("<H", rest), (2,))
            rest = rest[2:]
            for letter in (65, 98):
                got, size = struct.unpack_from("<IH", rest)
                small, rest = rest[6:6 + size], rest[6 + size:]
                self.assertEqual(got, letter)
                self.assertEqual(font_trim._cmap(small, font_trim._tables(small)), {letter: 1})
                self.assertLess(size, 800)
        self.assertEqual(rest, b"")
        with self.assertRaises(SystemExit):
            pkg.phone_font(b"nope")

    def test_startup_modules_keep_only_the_copy_that_runs(self):
        names = [name.replace(".", "_") for name in build_python.FROZEN]
        source = "".join(f'#include "frozen_modules/{name}.h"\n' for name in build_python.FROZEN)
        rows = "".join(f'    {{"{name}", _Py_M__{name}, (int)sizeof(_Py_M__{name}), false, GET_CODE({name})}},\n'
                       for name in names)
        out = build_python.ready_modules_only(source + rows)
        self.assertIn('    {"os", NULL, 0, false, GET_CODE(os)},\n', out)
        self.assertNotIn("sizeof", out)
        for other in (source, source.replace("frozen_modules/os.h", "") + rows, source + rows + "_Py_M__new, 3, false"):
            with self.assertRaises(SystemExit):
                build_python.ready_modules_only(other)

    def test_image_without_python_does_not_compile_archive(self):
        with mock.patch.object(pkg, 'stdlib_zip') as pack:
            build_initfs.include_python_bytecode({}, self.root)
            pack.assert_not_called()

    def test_pure_and_standard_interpreters_do_not_share_cached_builds(self):
        normal = build_python.target("aarch64")
        pure = build_python.target("aarch64", compact=True)
        self.assertEqual(normal.sysroot, pure.sysroot)
        self.assertNotEqual(normal.pyroot, pure.pyroot)
        self.assertNotEqual(normal.python_build, pure.python_build)
        self.assertNotEqual(normal.wrapper, pure.wrapper)
        self.assertIs(build_python.target("aarch64"), normal)
        self.assertIs(build_python.target("aarch32", compact=True), build_python.target("aarch32"))

    def host(self):
        candidate = os.environ.get('VIOLET_HOST_PYTHON312', pkg.HOST_PYTHON)
        if not Path(candidate).is_file():
            self.skipTest('CPython 3.12 unavailable; compatibility guards run without it')
        self.patch = mock.patch.object(pkg, 'HOST_PYTHON', candidate)
        self.patch.start()
        self.addCleanup(self.patch.stop)
        return candidate

    def test_archive_is_reproducible_importable_and_keeps_excluded_module_as_source(self):
        host = self.host()
        (self.lib / 'violet.py').write_text('edited = True\n')
        (self.lib / 'turtle.py').write_text('value = 17\n')
        (self.lib / 'stat.py').write_text('value = 18\n')
        first = pkg.stdlib_zip(self.root)
        self.assertEqual(first, pkg.stdlib_zip(self.root))
        stored = pkg.stdlib_zip(self.root, store_modules=True)
        with zipfile.ZipFile(io.BytesIO(first)) as z:
            self.assertIn('sample.pyc', z.namelist())
            self.assertNotIn('violet.pyc', z.namelist())
            self.assertNotIn('turtle.pyc', z.namelist())
            self.assertNotIn('stat.pyc', z.namelist())   # CPython has its own
            self.assertTrue(all(z.read(n)[:4] == bytes.fromhex('cb0d0d0a') for n in z.namelist()))
            self.assertNotIn(str(self.root).encode(), z.read('sample.pyc'))
            with zipfile.ZipFile(io.BytesIO(stored)) as pure:
                self.assertEqual(pure.namelist(), z.namelist())
                for name in z.namelist():
                    self.assertEqual(z.getinfo(name).compress_type, zipfile.ZIP_DEFLATED)
                    self.assertEqual(pure.getinfo(name).compress_type, zipfile.ZIP_STORED)
                    self.assertEqual(pure.read(name), z.read(name))
        archive = self.root / 'python312.zip'
        (self.lib / 'sample.py').write_text('value = 99\n')
        script = ('import sys; sys.path[:0]=sys.argv[1:]; import sample,turtle; '
                  'assert sample.value==42 and turtle.value==17; '
                  'assert sample.__file__.startswith(sys.argv[1]); '
                  'assert sample.__spec__.loader.get_code("sample").co_filename=="/lib/python3.12/sample.py"')
        for data in (first, stored):
            archive.write_bytes(data)
            subprocess.run([host, '-S', '-c', script, str(archive), str(self.lib)], check=True)

    def test_preview_archive_preserves_all_packages_and_source_optimization(self):
        host = self.host()
        encodings = Path(subprocess.check_output([host, '-S', '-c',
            'import encodings,os;print(os.path.dirname(encodings.__file__))'], text=True).strip())
        shutil.copytree(encodings, self.lib / 'encodings')
        (self.lib / 'violet.py').write_text('editable = True\n')
        (self.lib / 'sample.py').write_text('"kept docstring"\nvalue = __debug__\nassert value\n')
        (self.lib / 'venv').mkdir()
        (self.lib / 'venv/template.txt').write_text('retained template')
        (self.lib / 'venv/__init__.py').write_text(
            'import os\nwith open(os.path.join(os.path.dirname(__file__), "template.txt")) as f: value=f.read()\n')
        (self.lib / 'encodings/data.txt').write_text('kept package resource')
        archive = self.root / 'lib/python312.zip'
        archive.write_bytes(pkg.stdlib_zip(self.root, preview=True))
        with zipfile.ZipFile(archive) as z:
            expected = {str(p.relative_to(self.lib)) + 'c' for p in self.lib.rglob('*.py')
                        if p.relative_to(self.lib).parts[0] not in pkg.LEAVE_OUT}
            expected.add('encodings/data.txt')
            self.assertEqual(set(z.namelist()), expected)
            self.assertIn('encodings/cp1251.pyc', z.namelist())
            self.assertNotIn('venv/__init__.pyc', z.namelist())
            self.assertEqual(z.read('encodings/data.txt'), b'kept package resource')
        env = dict(os.environ, PYTHONHOME=str(self.root), PYTHONPATH='')
        script = ('import encodings.cp1251,sample,venv; '
                  'assert bytes([192]).decode("cp1251")=="\u0410"; '
                  'assert "python312.zip" in encodings.cp1251.__file__; '
                  'assert sample.value is True and sample.__doc__=="kept docstring"; '
                  'assert venv.value=="retained template"; '
                  'assert "python312.zip" not in venv.__file__')
        subprocess.run([host, '-S', '-c', script], env=env, check=True)

    def test_bad_library_source_fails_packaging(self):
        self.host()
        (self.lib / 'sample.py').write_text('def broken(\n')
        with self.assertRaises(subprocess.CalledProcessError):
            pkg.stdlib_zip(self.root)


if __name__ == '__main__':
    unittest.main()
