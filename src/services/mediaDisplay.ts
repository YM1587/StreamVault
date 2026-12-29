import type { Job, Selection, TransferProgress } from './mediaClient';

export const activeStates = new Set(['queued', 'downloading', 'processing', 'verifying']);
export function formatBytes(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes, index = 0;
  while (value >= 1000 && index < units.length - 1) { value /= 1000; index++; }
  return `${value.toFixed(index ? 1 : 0)} ${units[index]}`;
}
export function formatDuration(seconds: number | null) {
  if (seconds == null) return 'Unknown length';
  const total = Math.round(seconds), hours = Math.floor(total / 3600);
  const minutes = Math.floor(total / 60) % 60, rest = String(total % 60).padStart(2, '0');
  return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`;
}
export function selectionSummary(selection: Selection) {
  const { media_type, height, fps, dynamic_range, bytes, estimated } = selection;
  return [
    media_type === 'audio' ? 'Audio only' : height ? `${height}p` : 'Video',
    media_type === 'video' && fps ? `${Number(fps.toFixed(2))} fps` : null,
    media_type === 'video' && dynamic_range && dynamic_range.toUpperCase() !== 'SDR' ? dynamic_range : null,
    bytes == null ? 'Unknown size' : `${estimated ? '≈' : ''}${formatBytes(bytes)}`,
  ].filter(Boolean).join(' · ');
}
export function transferSummary(progress: TransferProgress | undefined | null, now = Date.now()) {
  if (!progress) return { percent: null, size: 'Connecting…', speed: '—', phase: '' };
  const percent = progress.total && progress.total > 0 ? Math.min(100, Math.floor(progress.done / progress.total * 100)) : null;
  return {
    percent,
    size: `${formatBytes(progress.done)}${progress.total ? ` / ${progress.estimated ? '≈' : ''}${formatBytes(progress.total)}` : ' · total unknown'}`,
    speed: progress.speed != null && now - progress.updated_at < 5000 ? `${formatBytes(progress.speed)}/s` : 'Waiting…',
    phase: progress.phase,
  };
}
export function mediaDetails(job: Job) {
  const d = job.details;
  if (!d) return 'Details unavailable';
  return [d.size_bytes != null ? formatBytes(d.size_bytes) : null, d.format,
    d.media_type === 'video' && d.height ? `${d.height}p` : null,
    d.media_type === 'video' && d.fps ? `${Number(d.fps.toFixed(2))} fps` : null,
    d.media_type === 'audio' && d.bitrate_kbps ? `≈${Math.round(d.bitrate_kbps)} kbps` : null,
  ].filter(Boolean).join(' · ') || (d.media_type === 'audio' ? 'Audio' : 'Video');
}
export function collectionGroups(jobs: Job[], category: 'Playlists' | 'Channels') {
  const groups = new Map<string, { id: string; name: string; jobs: Job[] }>();
  for (const job of jobs) {
    const id = category === 'Playlists' ? job.playlist_url : job.channel_id || job.channel;
    const name = category === 'Playlists' ? job.playlist_name : job.channel;
    if (!id || !name) continue;
    const group = groups.get(id) || { id, name, jobs: [] };
    group.jobs.push(job); groups.set(id, group);
  }
  return [...groups.values()].sort((a, b) => a.name.localeCompare(b.name));
}
