import { errorText } from './errorText';
import { mediaClient } from './mediaClient';

export type BatchItem = { title: string; url: string; playlist_name?: string; playlist_url?: string };
export type BatchProgress = { total: number; processed: number; queued: number; failures: { title: string; error: string }[] };

// Analyze and enqueue one at a time: keep extractor memory bounded and never
// let the analysis cache expire while waiting for the rest of a playlist.
export async function queueLinks(items: BatchItem[], quality: string,
  update: (progress: BatchProgress) => void, stopped: () => boolean,
  client: Pick<typeof mediaClient, 'analyze' | 'enqueue'> = mediaClient,
) {
  const progress: BatchProgress = { total: items.length, processed: 0, queued: 0, failures: [] };
  for (const item of items) {
    if (stopped()) break;
    try {
      const media = await client.analyze(item.url);
      if (stopped()) break;
      if (item.playlist_url) {
        await client.enqueue(media.analysis_id, quality, { name: item.playlist_name || 'Playlist', url: item.playlist_url });
      } else { await client.enqueue(media.analysis_id, quality); }
      progress.queued++;
    } catch (error) {
      progress.failures.push({ title: item.title, error: errorText(error) });
    }
    progress.processed++;
    update({ ...progress, failures: [...progress.failures] });
  }
  return progress;
}
