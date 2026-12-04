"""Exercise the exact staged binaries without depending on a user's installed tools."""
import argparse
import functools
import hashlib
import http.server
import json
import os
import shutil
import subprocess
import tempfile
import threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

def run(*args, cwd=None):
    result = subprocess.run([str(a) for a in args], capture_output=True, text=True, timeout=60, cwd=cwd)
    if result.returncode:
        raise RuntimeError(f'{Path(args[0]).name} failed ({result.returncode}):\n{result.stderr[-4000:]}\n{result.stdout[-1000:]}')
    return result.stdout

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('target')
    args = parser.parse_args()
    suffix = '.exe' if 'windows' in args.target else ''
    with tempfile.TemporaryDirectory(prefix='streamvault-tools-') as tmp:
        directory = Path(tmp)
        tools = {}
        versions = {}
        for name in ('yt-dlp', 'ffmpeg', 'ffprobe', 'node'):
            source = ROOT / 'src-tauri/binaries' / f'{name}-{args.target}{suffix}'
            destination = directory / (name + suffix)
            shutil.copyfile(source, destination)
            destination.chmod(0o755)
            tools[name] = destination
            flag = '-version' if name in ('ffmpeg', 'ffprobe') else '--version'
            versions[name] = run(destination, flag).splitlines()[0]
        expected_arch = 'arm64' if args.target.startswith('aarch64') else 'x64'
        assert run(tools['node'], '-p', 'process.arch').strip() == expected_arch
        run(tools['node'], '-e', 'if (6 * 7 !== 42) process.exit(1)')
        fixture = directory / 'fixture.mp4'
        run(tools['ffmpeg'], '-hide_banner', '-loglevel', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=128x72:rate=10', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=44100', '-t', '1', '-c:v', 'mpeg4', '-c:a', 'aac', fixture)
        handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=directory)
        server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            url = f'http://127.0.0.1:{server.server_port}/fixture.mp4'
            output = directory / 'download.mp4'
            run(tools['yt-dlp'], '--ignore-config', '--js-runtimes', f"node:{tools['node']}", '--ffmpeg-location', directory, '--no-playlist', '-o', output, url)
            assert hashlib.sha256(output.read_bytes()).digest() == hashlib.sha256(fixture.read_bytes()).digest()
            merged = directory / 'verified.mkv'
            run(tools['ffmpeg'], '-v', 'error', '-i', output, '-c', 'copy', merged)
            probe = json.loads(run(tools['ffprobe'], '-v', 'error', '-show_streams', '-of', 'json', merged))
            assert {s['codec_type'] for s in probe['streams']} == {'video', 'audio'}
            video = next(s for s in probe['streams'] if s['codec_type'] == 'video')
            assert (video['width'], video['height']) == (128, 72)
        finally:
            server.shutdown(); server.server_close(); worker.join()
        report = ROOT / 'src-tauri/resources/third-party/smoke-test.json'
        report.write_text(json.dumps({'target': args.target, 'versions': versions, 'fixture_download_merge_probe': 'passed'}, indent=2) + '\n')
        print(report.read_text())

if __name__ == '__main__':
    main()
