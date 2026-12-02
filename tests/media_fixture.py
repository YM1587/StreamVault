"""Generate and download synthetic media through a controlled local HTTP server."""

import argparse
import functools
import http.server
import json
import shutil
import subprocess
import tempfile
import threading
from pathlib import Path


def run(*arguments):
    subprocess.run(arguments, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=90)


def verify_media(path, expect_audio=True):
    result = subprocess.run(
        ["ffprobe", "-v", "error", "-show_entries", "stream=codec_type,width,height", "-of", "json", str(path)],
        check=True, capture_output=True, text=True, timeout=15,
    )
    streams = json.loads(result.stdout)["streams"]
    has_audio = any(stream.get("codec_type") == "audio" for stream in streams)
    if has_audio != expect_audio:
        raise AssertionError("Downloaded fixture has an unexpected audio stream state")
    if not any(stream.get("codec_type") == "video" and stream.get("width") == 3840 and stream.get("height") == 2160 for stream in streams):
        raise AssertionError("Downloaded fixture did not preserve native 4K resolution")
    return streams


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--serve", action="store_true", help="keep the synthetic fixture available for a desktop test")
    args = parser.parse_args()
    missing = [name for name in ("ffmpeg", "ffprobe", "yt-dlp") if shutil.which(name) is None]
    if missing:
        raise RuntimeError("Required media tools are missing: " + ", ".join(missing))
    with tempfile.TemporaryDirectory(prefix="streamvault-fixture-") as temporary:
        directory = Path(temporary)
        source = directory / "synthetic-4k.mp4"
        run(
            "ffmpeg", "-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "color=c=teal:size=3840x2160:rate=1:duration=1",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
            "-c:v", "libx264", "-preset", "ultrafast", "-crf", "35", "-threads", "2",
            "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", str(source),
        )
        video_only = directory / "synthetic-4k-video-only.mp4"
        run("ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(source), "-c:v", "copy", "-an", str(video_only))
        handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=directory)
        try:
            server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        except PermissionError:
            server = None
        thread = None
        if server is not None:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
        try:
            url = f"http://127.0.0.1:{server.server_port}/{source.name}" if server else source.as_uri()
            if args.serve:
                if server is None:
                    raise RuntimeError("This environment does not permit a local fixture server")
                print(f"Controlled fixture URL: {url}", flush=True)
                print(f"Video-only fixture URL: http://127.0.0.1:{server.server_port}/{video_only.name}", flush=True)
                thread.join()
                return
            output = directory / "downloaded.mp4"
            options = ["--enable-file-urls"] if server is None else []
            run("yt-dlp", "--ignore-config", "--no-playlist", "--no-overwrites", *options, "-o", str(output), url)
            streams = verify_media(output)
            video_url = f"http://127.0.0.1:{server.server_port}/{video_only.name}" if server else video_only.as_uri()
            video_output = directory / "downloaded-video-only.mp4"
            run("yt-dlp", "--ignore-config", "--no-playlist", "--no-overwrites", *options, "-o", str(video_output), video_url)
            video_streams = verify_media(video_output, expect_audio=False)
            transport = "local HTTP" if server else "local file fallback (socket denied)"
            print(f"Verified synthetic download via {transport}: {output.stat().st_size} bytes; {len(streams)} streams; 3840x2160 video")
            print(f"Verified video-only download via {transport}: {video_output.stat().st_size} bytes; {len(video_streams)} stream; 3840x2160 video")
        finally:
            if server is not None:
                server.shutdown()
                server.server_close()
                thread.join(timeout=5)


if __name__ == "__main__":
    main()
