"""Seconds-long host tests for the QA harness, never a device test."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import audit_core as a
import audit_bundle
import prepare


class AuditTests(unittest.TestCase):
    def setUp(self):
        # Exercise the real staging and digest checks without a phone SDK build.
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        fixture = Path(temp.name) / 'subprocess.py'
        fixture.write_bytes(b'# test subprocess fixture\n')
        self.fixture = fixture
        for name, value in [('SUBPROCESS', fixture),
                            ('SUBPROCESS_SHA', hashlib.sha256(fixture.read_bytes()).hexdigest())]:
            override = patch.object(prepare, name, value)
            override.start()
            self.addCleanup(override.stop)

    def test_changed_subprocess_rejected(self):
        self.fixture.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'mismatched'):
            prepare.prepare(self.fixture.parent / 'out')

    def test_original_audit_fields_and_no_mutation(self):
        with tempfile.TemporaryDirectory() as td:
            for name in ['qacnext','qarustnext']:
                root=Path(td)/name
                root.mkdir()
                program=b'proof'
                source='use std::{fs};' if name=='qarustnext' else '#![no_std]'
                (root/'program').write_bytes(program)
                (root/'project.json').write_text(json.dumps({'source':source,'program_sha256':hashlib.sha256(program).hexdigest()}))
            before={str(p):p.read_bytes() for p in Path(td).rglob('*') if p.is_file()}
            r=a.audit(td)
            self.assertEqual(r['qacnext']['matching_prefix_lengths'],[5])
            self.assertTrue(r['qacnext']['no_std'])
            self.assertTrue(r['qarustnext']['uses_std_fs'])
            self.assertEqual(r['qacnext']['expected'],r['qacnext']['actual'])
            self.assertEqual(before,{str(p):p.read_bytes() for p in Path(td).rglob('*') if p.is_file()})

    def test_fixed_fixture(self):
        f=a.fixture()
        self.assertEqual(set(f),{'Cargo.toml','.cargo/config.toml','src/main.rs','math/Cargo.toml','math/src/lib.rs'})
        self.assertNotIn('--edition=2021',a.rustflags())
        self.assertNotIn('build.rs',f)
        self.assertIn('probe-math={path="math"}',f['Cargo.toml'])

    def test_failed_build_then_fresh_recovery(self):
        for app_id in ['native-audit','nativeaudit']:
            with self.subTest(app_id=app_id):
                self.check_failed_build_then_fresh_recovery(app_id)

    def check_failed_build_then_fresh_recovery(self,app_id):
        with tempfile.TemporaryDirectory() as td:
            tools=Path(td)/'tools'
            installed=Path(td)/'installed'
            installed.mkdir()
            for name in audit_bundle.AUDIT_FILES:
                (installed/name).write_bytes(b'fixed QA installed file')
            for rel in ['bin/rustc','bin/rust-lld','lib/relro-seal.o','lib/no-unwind.ld','lib/rustlib/aarch64-unknown-linux-musl/lib/self-contained/rcrt1.o']:
                p=tools/rel;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(b'fixture')
            original_hash=a.file_hash
            def fake_hash(path):
                return a.config.CARGO_SHA256 if path=='/bin/cargo' else original_hash(path)
            seen=[]
            def fake_run(argv,**kw):
                seen.append(kw)
                self.assertEqual(argv,['/bin/cargo','build','--offline','--release'])
                self.assertEqual(kw['env']['CARGO_BUILD_JOBS'],'1')
                self.assertEqual(kw['env']['RUSTC'],str(tools)+'/bin/rustc')
                self.assertNotIn('RUSTFLAGS',kw['env'])
                self.assertTrue(kw['cwd'].startswith(td+'/work/'))
                kw['stderr'].write(b'known build diagnostic')
                rc=1 if len(seen)==1 else 0
                if rc==0:
                    out=Path(kw['env']['CARGO_TARGET_DIR'])/'release/cargo-local-probe'
                    out.parent.mkdir();out.write_bytes(b'\x7fELFknown fixture')
                return subprocess.CompletedProcess(argv,rc)
            with patch.object(a.config,'APP_ID',app_id),patch.object(a.config,'ROOT',td+'/work'),patch.object(a.config,'INSTALLED',str(installed)),patch.object(a.config,'TOOLS',str(tools)),patch.object(a,'file_hash',side_effect=fake_hash),patch.object(a.subprocess,'run',side_effect=fake_run):
                fail=a.build();good=a.build()
            self.assertEqual(fail['returncode'],1)
            self.assertEqual(good['returncode'],0)
            self.assertNotEqual(fail['run'],good['run'])
            self.assertFalse(good['installed'])
            self.assertFalse(good['executed_mutable_output'])
            self.assertTrue(Path(fail['run']+'/receipt.json').is_file())
            self.assertTrue(Path(good['run']+'/receipt.json').is_file())
            self.assertTrue(Path(good['candidate']).is_file())
            self.assertEqual(good['candidate_app_id'],app_id)
            self.assertEqual(Path(good['candidate']).name,app_id+'.vbdl')
            self.assertEqual(good['candidate_caps'],[])

    def test_phone_candidate_matches_existing_bundler(self):
        import importlib.util
        spec=importlib.util.spec_from_file_location('vbundle',prepare.REPO/'tools/vbundle.py')
        v=importlib.util.module_from_spec(spec);spec.loader.exec_module(v)
        files={n:b'fixed fixture '+n.encode() for n in audit_bundle.AUDIT_FILES}
        files.update({'cargo-proof':b'\x7fELF'+b'X'*70000,'cargo-proof.json':b'{"returncode":0}'})
        with tempfile.TemporaryDirectory() as td:
            for name,data in files.items():
                p=Path(td)/name;p.write_bytes(data)
                p.chmod(0o755 if name in ('main.py','cargo-proof') else 0o644)
            self.assertEqual(audit_bundle.pack(files),v.pack_bundle(Path(td),'main.py','caps:\n'))
        with self.assertRaises(ValueError):audit_bundle.pack({'unrelated':b'file'})

    def test_missing_asset_actionable(self):
        with tempfile.TemporaryDirectory() as td,patch.object(a.config,'TOOLS',td),patch.object(a,'file_hash',return_value=a.config.CARGO_SHA256):
            with self.assertRaisesRegex(RuntimeError,'Missing native-tools asset: bin/rustc'):
                a.build()

    def test_bad_cargo_hash_never_spawns(self):
        with patch.object(a,'file_hash',return_value='wrong'),patch.object(a.subprocess,'run') as run:
            with self.assertRaisesRegex(RuntimeError,'Cargo asset hash mismatch'):
                a.build()
            run.assert_not_called()

    def test_same_slot_capless_bundle(self):
        with tempfile.TemporaryDirectory() as td:
            report=prepare.prepare(td)
            self.assertEqual(report['app_id'],'native-audit')
            self.assertEqual(report['caps'],[])
            self.assertEqual(report['entry'],'main.py')
            self.assertFalse(report['contains_installed_proof'])
            raw=Path(report['bundle']).read_bytes()
            self.assertEqual(raw[:8],b'VBDL1\0\0\0')
            self.assertEqual(hashlib.sha256(raw).hexdigest(),report['sha256'])

    def test_sealed_app_id_variants_and_no_duplicate_target(self):
        for app_id in ['native-audit','nativeaudit']:
            with self.subTest(app_id=app_id),tempfile.TemporaryDirectory() as td:
                report=prepare.prepare(td,app_id=app_id)
                config={}
                exec((Path(td)/'package/audit_config.py').read_text(),config)
                self.assertEqual(config['APP_ID'],app_id)
                self.assertEqual(config['ROOT'],'/data/'+app_id)
                self.assertEqual(config['INSTALLED'],'/apps/'+app_id)
                self.assertEqual(report['app_id'],app_id)
                self.assertEqual(Path(report['bundle']).name,app_id+'.vbdl')
                self.assertEqual(report['caps'],[])
                before=Path(report['bundle']).read_bytes()
                other='nativeaudit' if app_id=='native-audit' else 'native-audit'
                with self.assertRaisesRegex(ValueError,'fresh output'):
                    prepare.prepare(td,app_id=other)
                self.assertEqual(Path(report['bundle']).read_bytes(),before)
                self.assertFalse((Path(td)/(other+'.vbdl')).exists())

    def test_invalid_app_ids_rejected_before_writes(self):
        for app_id in ['',None,123,'Nativeaudit','native/audit','../audit','-audit','audit-','native--audit','abcdefghijklmn','audit1']:
            with self.subTest(app_id=app_id),tempfile.TemporaryDirectory() as td:
                out=Path(td)/'untouched'
                with self.assertRaises(ValueError):
                    prepare.prepare(out,app_id=app_id)
                self.assertFalse(out.exists())

    def test_proof_cannot_silently_change_target(self):
        with tempfile.TemporaryDirectory() as td:
            proof=Path(td)/'proof';proof.mkdir()
            (proof/'receipt.json').write_text(json.dumps({'returncode':0,'candidate_app_id':'nativeaudit'}))
            with self.assertRaisesRegex(ValueError,'differs from the sealed target'):
                prepare.prepare(Path(td)/'out',proof,app_id='native-audit')
            self.assertFalse((Path(td)/'out/native-audit.vbdl').exists())


if __name__=='__main__':unittest.main()
