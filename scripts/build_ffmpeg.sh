#!/usr/bin/env bash
# Build separate LGPL executables; StreamVault does not link FFmpeg libraries.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
target="${1:?Pass the Rust target triple}"
case "$target" in
  x86_64-unknown-linux-gnu|x86_64-apple-darwin|aarch64-apple-darwin) suffix="" ;;
  x86_64-pc-windows-msvc) suffix=".exe" ;;
  *) echo 'Unsupported target' >&2; exit 1 ;;
esac
cd "$root/.packaging-build/ffmpeg/ffmpeg-8.0.1"
flags=(--disable-autodetect --disable-network --disable-doc --disable-debug --disable-x86asm
  --disable-shared --enable-static --disable-gpl --disable-nonfree --disable-everything
  --enable-ffmpeg --enable-ffprobe --disable-ffplay --enable-avfilter --enable-swresample --enable-swscale
  --enable-demuxers --enable-muxers --enable-parsers --enable-protocol=file,pipe
  --enable-decoder=wrapped_avframe,aac,alac,flac,h264,hevc,mjpeg,mp3,mpeg4,opus,png,rawvideo,vorbis,vp8,vp9,av1,pcm_s16le
  --enable-encoder=mpeg4,aac,pcm_s16le --enable-filter=testsrc2,sine,format,aformat,aresample,anull,null
  --enable-indev=lavfi)
if [[ "$target" == x86_64-pc-windows-msvc ]]; then
  extra=(--target-os=mingw32 --arch=x86_64 --cc=gcc --disable-pthreads --enable-w32threads --extra-ldflags=-static)
  printf '%s\n' './configure' "${flags[@]}" "${extra[@]}" > "$root/src-tauri/resources/third-party/ffmpeg-build-flags.txt"
  ./configure "${flags[@]}" "${extra[@]}"
else
  printf '%s\n' './configure' "${flags[@]}" > "$root/src-tauri/resources/third-party/ffmpeg-build-flags.txt"
  ./configure "${flags[@]}"
fi
make -j "${FFMPEG_BUILD_JOBS:-2}"
for binary in ffmpeg ffprobe; do
  cp "$binary$suffix" "$root/src-tauri/binaries/$binary-$target$suffix"
done
