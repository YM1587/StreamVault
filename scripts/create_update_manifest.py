"""Create Tauri's public update index from the signed release assets."""
import json
import sys
from pathlib import Path
from urllib.parse import quote

from check_release_version import validate

TARGETS = {
    'linux-x86_64': ('x86_64-unknown-linux-gnu', '.AppImage'),
    'windows-x86_64': ('x86_64-pc-windows-msvc', '.exe'),
    'darwin-x86_64': ('x86_64-apple-darwin', '.app.tar.gz'),
    'darwin-aarch64': ('aarch64-apple-darwin', '.app.tar.gz'),
}

def make_manifest(tag, directory):
    version = validate(tag)
    platforms = {}
    for platform, (target, extension) in TARGETS.items():
        matches = list(directory.glob(f'{target}-*{extension}'))
        if len(matches) != 1:
            raise ValueError(f'Expected one {platform} update bundle, found {len(matches)}')
        bundle = matches[0]
        signature = Path(str(bundle) + '.sig')
        if not signature.is_file() or not signature.read_text().strip():
            raise ValueError(f'Missing signature for {platform}')
        platforms[platform] = {
            'url': f'https://github.com/YM1587/StreamVault/releases/download/{quote(tag)}/{quote(bundle.name)}',
            'signature': signature.read_text().strip(),
        }
    return {'version': version, 'platforms': platforms}

if __name__ == '__main__':
    tag, path = sys.argv[1:]
    directory = Path(path)
    (directory / 'latest.json').write_text(json.dumps(make_manifest(tag, directory), indent=2) + '\n')
