"""Packaging regression tests: no network or platform tools required."""
import importlib.util
import io
import json
import tempfile
import unittest
import tarfile
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
def module(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'scripts' / (name + '.py'))
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result

prepare = module('prepare_sidecars')
artifacts = module('verify_artifacts')
version = module('check_release_version')
sys.path.insert(0, str(ROOT / 'scripts'))
manifest = module('create_update_manifest')

class PackagingTests(unittest.TestCase):
    def test_archive_rejects_path_escape(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / 'bad.tar'
            with tarfile.open(archive, 'w') as out:
                info = tarfile.TarInfo('../escaped'); info.size = 1
                out.addfile(info, io.BytesIO(b'x'))
            with self.assertRaises(ValueError): prepare.extract(archive, root / 'extract')
            self.assertFalse((root / 'escaped').exists())

    def test_invalid_checksum_is_never_accepted(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); source = root / 'source'; source.write_bytes(b'invalid')
            cache = root / 'cache'; cache.mkdir()
            with self.assertRaises(ValueError):
                prepare.download({'url':source.as_uri(),'sha256':'0'*64}, cache)
            self.assertFalse((cache/'source').exists())

    def test_missing_installer_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root/'candidate.exe').write_bytes(b'installer')
            with self.assertRaises(ValueError): artifacts.collect('x86_64-pc-windows-msvc',root,root/'out')

    def test_collects_dmg_without_rejecting_app_internal_links(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); bundle = root/'bundle'; bundle.mkdir()
            (bundle/'dmg').mkdir()
            (bundle/'dmg/StreamVault.dmg').write_bytes(b'installer')
            (bundle/'macos').mkdir()
            (bundle/'macos/StreamVault.app.tar.gz').write_bytes(b'update')
            (bundle/'macos/StreamVault.app.tar.gz.sig').write_bytes(b'signature')
            app = bundle/'StreamVault.app'; app.mkdir()
            (app/'empty-resource').write_bytes(b'')
            files = artifacts.collect('aarch64-apple-darwin',bundle,root/'out')
            self.assertEqual(len(files),1)
            self.assertTrue((root/'out/aarch64-apple-darwin-StreamVault.dmg').exists())

    def test_tag_matches_all_package_versions(self):
        current=json.loads((ROOT/'package.json').read_text())['version']
        self.assertEqual(version.validate('v'+current),current)
        with self.assertRaises(ValueError):version.validate('v999.999.999')

    def test_all_targets_have_pinned_hashes(self):
        lock=json.loads((ROOT/'packaging/sidecars.lock.json').read_text())
        self.assertEqual(set(lock['targets']),set(artifacts.EXPECTED))
        for target in lock['targets'].values():
            for tool in target.values():
                self.assertRegex(tool['sha256'],r'^[a-f0-9]{64}$')
                self.assertTrue(tool['url'].startswith('https://'))

    def test_update_manifest_requires_signed_assets_for_every_platform(self):
        tag = 'v' + json.loads((ROOT/'package.json').read_text())['version']
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            for target, extension in manifest.TARGETS.values():
                asset = directory / f'{target}-StreamVault{extension}'
                asset.write_bytes(b'update')
                Path(str(asset) + '.sig').write_text('signed-value')
            result = manifest.make_manifest(tag, directory)
            self.assertEqual(set(result['platforms']), set(manifest.TARGETS))
            Path(str(asset) + '.sig').unlink()
            with self.assertRaises(ValueError):
                manifest.make_manifest(tag, directory)
