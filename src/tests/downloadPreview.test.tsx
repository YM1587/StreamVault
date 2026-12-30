import { describe, expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { DownloadPreview, type Preview } from '../components/DownloadPreview';
import { linkKind } from '../services/linkKind';
import { formatDuration, selectionSummary } from '../services/mediaDisplay';
import type { PlaylistItem, Selection } from '../services/mediaClient';

const noop = vi.fn();
const render = (preview: Preview) => renderToStaticMarkup(<DownloadPreview preview={preview} quality="best" disabled={false} onChoose={noop} onSelect={noop} onDownload={noop} onCancel={noop}/>);
const item = (title: string): PlaylistItem => ({ title, url: `https://example.com/${title}`, playlist_name: 'Album', playlist_url: 'https://example.com/playlist', duration_seconds: 65 });
const selection: Selection = { media_type: 'video', height: 1080, fps: 29.97, dynamic_range: 'SDR', bytes: 12_000_000, estimated: true, has_audio: true };

describe('link kind', () => {
  it('asks when a video link also names a playlist', () => {
    expect(linkKind('https://www.youtube.com/watch?v=abc&list=PL1&index=2')).toBe('choose');
    expect(linkKind('https://youtu.be/abc?list=RDabc')).toBe('choose');
  });
  it('recognizes plain playlists and plain videos', () => {
    expect(linkKind('https://www.youtube.com/playlist?list=PL1')).toBe('playlist');
    expect(linkKind('https://www.youtube.com/watch?v=abc')).toBe('video');
    expect(linkKind('https://www.youtube.com/watch?v=abc&list=')).toBe('video');
    expect(linkKind('not a link')).toBe('video');
  });
});

describe('download preview', () => {
  it('offers the single video and the playlist', () => {
    const html = render({ kind: 'choose' });
    expect(html).toContain('Just this video');
    expect(html).toContain('Whole playlist');
  });
  it('counts only selected playlist items and needs at least one', () => {
    const items = [item('One'), item('Two')];
    const some = render({ kind: 'playlist', items, selected: new Set([1]) });
    expect(some).toContain('1 of 2 selected');
    expect(some).toContain('Download 1 video<');
    expect(some).toContain('1:05');
    expect(render({ kind: 'playlist', items, selected: new Set() })).toMatch(/disabled=""[^>]*>Download 0 videos/);
  });
  it('labels sizes as approximate or unknown', () => {
    expect(selectionSummary(selection)).toBe('1080p · 29.97 fps · ≈12.0 MB');
    expect(selectionSummary({ ...selection, bytes: null, dynamic_range: 'HDR10' })).toBe('1080p · 29.97 fps · HDR10 · Unknown size');
    expect(selectionSummary({ ...selection, media_type: 'audio', height: null, estimated: false })).toBe('Audio only · 12.0 MB');
  });
  it('formats lengths', () => {
    expect(formatDuration(3725)).toBe('1:02:05');
    expect(formatDuration(null)).toBe('Unknown length');
  });
});
