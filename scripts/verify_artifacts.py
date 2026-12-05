"""Collect installer files only, with dependency evidence and reproducible checksums."""
import argparse
import hashlib
import json
import shutil
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXPECTED = {
    'x86_64-pc-windows-msvc': ('.exe', '.msi'),
    'x86_64-unknown-linux-gnu': ('.deb', '.AppImage'),
    'x86_64-apple-darwin': ('.dmg',),
    'aarch64-apple-darwin': ('.dmg',),
}

def sha256(path):
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()

def collect(target, bundle_dir, output):
    suffixes = EXPECTED[target]
    # macOS .app bundles legitimately contain symlinks: collect the DMG, not
    # every file inside the app or unrelated intermediate bundler resources.
    installer_dirs = {
        '.deb': 'deb', '.AppImage': 'appimage', '.exe': 'nsis',
        '.msi': 'msi', '.dmg': 'dmg',
    }
    files = sorted(
        p for suffix in suffixes
        for p in (bundle_dir / installer_dirs[suffix]).glob('*' + suffix)
        if p.is_file()
    )
    for suffix in suffixes:
        if not any(p.name.endswith(suffix) for p in files):
            raise ValueError('Missing installer format: ' + suffix)
    output.mkdir(parents=True, exist_ok=True)
    for path in files:
        if path.is_symlink() or path.stat().st_size == 0:
            raise ValueError('Invalid installer: ' + str(path))
        shutil.copyfile(path, output / f'{target}-{path.name}')
    update_bundle = next(p for p in files if p.name.endswith(('.AppImage', '.exe', '.dmg')))
    if target.endswith('apple-darwin'):
        update_bundle = next((bundle_dir / 'macos').glob('*.app.tar.gz'))
        shutil.copyfile(update_bundle, output / f'{target}-{update_bundle.name}')
    signature = Path(str(update_bundle) + '.sig')
    if not signature.is_file() or signature.stat().st_size == 0:
        raise ValueError('Missing updater signature: ' + str(signature))
    shutil.copyfile(signature, output / f'{target}-{signature.name}')
    return files

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('target', choices=EXPECTED)
    parser.add_argument('bundle_dir', type=Path)
    args = parser.parse_args()
    output = ROOT / 'artifacts' / args.target
    if output.exists():
        for stale in output.iterdir():
            if stale.is_file():
                stale.unlink()
    collect(args.target, args.bundle_dir.resolve(strict=True), output)
    notices = ROOT / 'src-tauri/resources/third-party'
    lock = json.loads((ROOT / 'packaging/sidecars.lock.json').read_text())
    with zipfile.ZipFile(output / f'{args.target}-dependency-sources-and-notices.zip', 'w', zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(notices.rglob('*')):
            if path.is_file(): archive.write(path, 'notices/' + path.relative_to(notices).as_posix())
        for name in ('ffmpeg_source', 'yt_dlp_source'):
            source = ROOT / '.packaging-cache' / lock[name]['url'].rsplit('/', 1)[1]
            if sha256(source) != lock[name]['sha256']: raise ValueError('Source checksum changed')
            archive.write(source, 'sources/' + source.name)
        archive.write(ROOT / 'scripts/build_ffmpeg.sh', 'build_ffmpeg.sh')
    files = sorted(p for p in output.iterdir() if p.is_file() and not p.name.endswith('SHA256SUMS'))
    (output / f'{args.target}-SHA256SUMS').write_text(''.join(f'{sha256(p)}  {p.name}\n' for p in files))
    print('Prepared release artifacts:', output)

if __name__ == '__main__':
    main()
