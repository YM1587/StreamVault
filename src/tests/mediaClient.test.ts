import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { mediaClient } from '../services/mediaClient';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));

const mockedInvoke = vi.mocked(invoke);

beforeEach(() => mockedInvoke.mockReset());

describe('desktop media contract', () => {
  it('accepts available native formats without inventing resolutions', async () => {
    mockedInvoke.mockResolvedValue({
      analysis_id: '5de4e7f2-0c45-4f64-b82d-0321551987ee',
      title: 'Synthetic fixture', source: 'example.com', duration_seconds: 1,
      recommended_format_id: 'video',
      formats: [{ id: 'video', width: 3840, height: 2160, fps: 30, video_codec: 'h264', audio_codec: 'aac', container: 'mp4', estimated_bytes: 12000000, size_basis: 'estimated', dynamic_range: 'HDR10', bitrate_kbps: 8500 }],
    });
    const result = await mediaClient.analyze('https://example.com/fixture');
    expect(result.formats.map(format => format.height)).toEqual([2160]);
    expect(result.recommended_format_id).toBe('video');
    expect(result.formats[0].dynamic_range).toBe('HDR10');
    expect(result.formats[0].bitrate_kbps).toBe(8500);
    expect(result.formats[0].size_basis).toBe('estimated');
    expect(mockedInvoke).toHaveBeenCalledWith('analyze_media', { url: 'https://example.com/fixture' });
  });

  it('rejects a backend response with an invalid job state', async () => {
    mockedInvoke.mockResolvedValue([{
      id: '5de4e7f2-0c45-4f64-b82d-0321551987ee', title: 'Fixture',
      state: 'completed_without_verification', path: null, error: null,
      created_at: '2026-12-01T00:00:00Z', attempt: 1,
    }]);
    await expect(mediaClient.listJobs()).rejects.toThrow();
  });
});
