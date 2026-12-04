"""Fetch pinned tools/sources; verify hashes before extracting or executing anything."""
import argparse
import hashlib
import json
import os
import shutil
import tarfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'packaging/sidecars.lock.json'

def sha256(path):
    h = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()

def download(spec, cache):
    filename = spec['url'].rsplit('/', 1)[1]
    path = cache / filename
    if path.exists() and sha256(path) == spec['sha256']:
        return path
    request = urllib.request.Request(spec['url'], headers={'User-Agent': 'StreamVault-CI'})
    temporary = path.with_suffix(path.suffix + '.part')
    with urllib.request.urlopen(request, timeout=120) as response, temporary.open('wb') as out:
        shutil.copyfileobj(response, out)
    if sha256(temporary) != spec['sha256']:
        temporary.unlink()
        raise ValueError('Checksum mismatch: ' + filename)
    temporary.replace(path)
    return path

def safe_destination(root, name):
    destination = (root / name).resolve()
    if not destination.is_relative_to(root.resolve()):
        raise ValueError('Unsafe archive path: ' + name)
    return destination

def extract(archive, destination):
    destination.mkdir(parents=True, exist_ok=True)
    if zipfile.is_zipfile(archive):
        with zipfile.ZipFile(archive) as source:
            for member in source.infolist():
                path = safe_destination(destination, member.filename)
                if member.is_dir():
                    path.mkdir(parents=True, exist_ok=True)
                else:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with source.open(member) as stream, path.open('wb') as out:
                        shutil.copyfileobj(stream, out)
    else:
        with tarfile.open(archive) as source:
            for member in source:
                path = safe_destination(destination, member.name)
                if member.isdir():
                    path.mkdir(parents=True, exist_ok=True)
                elif member.isfile():
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with source.extractfile(member) as stream, path.open('wb') as out:
                        shutil.copyfileobj(stream, out)
                    path.chmod(member.mode & 0o777)
                # No links or device entries are needed for these tools/sources.

def main():
    lock = json.loads(MANIFEST.read_text())
    parser = argparse.ArgumentParser()
    parser.add_argument('target', choices=lock['targets'])
    args = parser.parse_args()
    cache = ROOT / '.packaging-cache'
    cache.mkdir(exist_ok=True)
    output = ROOT / 'src-tauri/binaries'
    notices = ROOT / 'src-tauri/resources/third-party'
    output.mkdir(parents=True, exist_ok=True)
    notices.mkdir(parents=True, exist_ok=True)
    spec = lock['targets'][args.target]
    suffix = '.exe' if 'windows' in args.target else ''
    yt = download(spec['yt_dlp'], cache)
    destination = output / f'yt-dlp-{args.target}{suffix}'
    shutil.copyfile(yt, destination)
    destination.chmod(0o755)
    node_archive = download(spec['node'], cache)
    node_root = cache / ('node-' + args.target)
    extract(node_archive, node_root)
    name = 'node.exe' if suffix else 'node'
    node = next(p for p in node_root.rglob(name) if p.is_file() and (suffix or p.parent.name == 'bin'))
    destination = output / f'node-{args.target}{suffix}'
    shutil.copyfile(node, destination)
    destination.chmod(0o755)
    shutil.copyfile(next(node_root.rglob('LICENSE')), notices / 'NODE-LICENSE.txt')
    ffmpeg = download(lock['ffmpeg_source'], cache)
    extract(ffmpeg, ROOT / '.packaging-build/ffmpeg')
    ffmpeg_root = ROOT / '.packaging-build/ffmpeg' / ('ffmpeg-' + lock['ffmpeg_version'])
    shutil.copyfile(ffmpeg_root / 'COPYING.LGPLv2.1', notices / 'FFMPEG-LGPL-2.1.txt')
    yt_source = download(lock['yt_dlp_source'], cache)
    yt_root = cache / 'yt-source'
    extract(yt_source, yt_root)
    shutil.copyfile(next(yt_root.rglob('LICENSE')), notices / 'YTDLP-LICENSE.txt')
    shutil.copyfile(download(lock['yt_dlp_notices'], cache), notices / 'YTDLP-THIRD-PARTY-LICENSES.txt')
    shutil.copyfile(MANIFEST, notices / 'sidecars.lock.json')
    print('Verified pinned sidecars and sources for', args.target)

if __name__ == '__main__':
    main()
