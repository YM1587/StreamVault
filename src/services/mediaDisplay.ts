import type { Job, TransferProgress } from './mediaClient';

export const activeStates = new Set(['queued', 'downloading', 'processing', 'verifying']);
export function formatBytes(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes, index = 0;
  while (value >= 1000 && index < units.length - 1) { value /= 1000; index++; }
  return `${value.toFixed(index ? 1 : 0)} ${units[index]}`;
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
