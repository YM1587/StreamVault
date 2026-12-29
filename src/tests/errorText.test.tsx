import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vitest';
import { z } from 'zod';
import { RecentActivity } from '../components/WorkViews';
import { errorText } from '../services/errorText';
import type { Job } from '../services/mediaClient';

it('passes on backend sentences and hides technical details', () => {
  const log = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  expect(errorText('This media is private.')).toBe('This media is private.');
  const fault = z.string().safeParse(1).error;
  expect(errorText(fault)).toMatch(/^Something went wrong/);
  expect(log).toHaveBeenCalledWith(fault);
  log.mockRestore();
});

it('shows why a download failed without opening its details', () => {
  const job: Job = {
    id: 'one', title: 'Clip', state: 'failed', path: null, error: 'This media is private.',
    created_at: '2026-12-29 00:00:00', attempt: 1, channel: null, channel_id: null,
    playlist_name: null, playlist_url: null, details: null, transfer: null,
  };
  const ignore = () => undefined;
  const actions = { onCancel: ignore, onRetry: ignore, onRemove: ignore, onOpen: ignore, onReveal: ignore, progress: {} };
  expect(renderToStaticMarkup(<RecentActivity jobs={[job]} actions={actions}/>)).toContain('This media is private.');
  const retried = { ...job, state: 'queued' as const };
  expect(renderToStaticMarkup(<RecentActivity jobs={[retried]} actions={actions}/>)).not.toContain('This media is private.');
});
