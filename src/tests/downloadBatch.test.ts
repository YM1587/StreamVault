import { describe, expect, it, vi } from 'vitest';
import { queueLinks } from '../services/downloadBatch';
import type { MediaInfo, Job } from '../services/mediaClient';

const items = ['one', 'two', 'three'].map(title => ({ title, url: `https://example.com/${title}` }));
const analyzed = { analysis_id: 'analysis' } as MediaInfo;

describe('saved-quality batch downloads', () => {
  it('reuses the quality for every item and continues after an unavailable item', async () => {
    const client = {
      analyze: vi.fn().mockResolvedValueOnce(analyzed).mockRejectedValueOnce(new Error('Unavailable')).mockResolvedValueOnce(analyzed),
      enqueue: vi.fn().mockResolvedValue({} as Job),
    };
    const result = await queueLinks(items, '1080', vi.fn(), () => false, client);
    expect(result).toMatchObject({ processed: 3, queued: 2, total: 3 });
    expect(result.failures[0].title).toBe('two');
    expect(client.enqueue.mock.calls).toEqual([['analysis', '1080'], ['analysis', '1080']]);
  });
  it('passes playlist membership into each saved job', async () => {
    const client = { analyze: vi.fn().mockResolvedValue(analyzed), enqueue: vi.fn().mockResolvedValue({} as Job) };
    await queueLinks([{...items[0],playlist_name:'Album',playlist_url:'https://example.com/playlist'}], 'best', vi.fn(), () => false, client);
    expect(client.enqueue).toHaveBeenCalledWith('analysis','best',{name:'Album',url:'https://example.com/playlist'});
  });
  it('stops after analysis without enqueueing when stop is requested', async () => {
    let stopped = false;
    const client = {
      analyze: vi.fn(async () => { stopped = true; return analyzed; }),
      enqueue: vi.fn(),
    };
    const result = await queueLinks(items, 'best', vi.fn(), () => stopped, client);
    expect(result.queued).toBe(0);
    expect(client.analyze).toHaveBeenCalledTimes(1);
    expect(client.enqueue).not.toHaveBeenCalled();
  });
});
