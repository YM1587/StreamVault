import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { z } from 'zod';

const formatSchema = z.object({
  id: z.string(),
  width: z.number().nullable(),
  height: z.number().nullable(),
  fps: z.number().nullable(),
  video_codec: z.string().nullable(),
  audio_codec: z.string().nullable(),
  container: z.string().nullable(),
  estimated_bytes: z.number().nullable(),
  size_basis: z.enum(['source_reported', 'estimated']).nullable().default(null),
  dynamic_range: z.string().nullable().default(null),
  bitrate_kbps: z.number().nullable().default(null),
});
const mediaSchema = z.object({
  analysis_id: z.string().uuid(),
  title: z.string(),
  source: z.string(),
  duration_seconds: z.number().nullable(),
  formats: z.array(formatSchema),
  recommended_format_id: z.string().nullable(),
});
const jobSchema = z.object({
  id: z.string().uuid(),
  title: z.string(),
  state: z.enum(['queued', 'downloading', 'processing', 'verifying', 'completed', 'failed', 'canceled', 'interrupted']),
  path: z.string().nullable(),
  error: z.string().nullable(),
  created_at: z.string(),
  attempt: z.number().int().positive(),
});
const settingsSchema = z.object({
  destination: z.string(),
  concurrency: z.number().int().min(1).max(5),
  theme: z.enum(['dark', 'light']),
  quality: z.string(),
});
const progressSchema = z.object({ id: z.string().uuid(), done: z.number().nonnegative(), total: z.number().nonnegative().nullable() });

export type MediaFormat = z.infer<typeof formatSchema>;
export type MediaInfo = z.infer<typeof mediaSchema>;
export type Job = z.infer<typeof jobSchema>;
export type Preferences = z.infer<typeof settingsSchema>;
export type JobProgress = z.infer<typeof progressSchema>;

export const mediaClient = {
  engineStatus: async () => z.record(z.string()).parse(await invoke('engine_status')),
  analyze: async (url: string) => mediaSchema.parse(await invoke('analyze_media', { url })),
  listJobs: async () => z.array(jobSchema).parse(await invoke('list_jobs')),
  getSettings: async () => settingsSchema.parse(await invoke('get_settings')),
  pickDestination: async () => z.string().nullable().parse(await invoke('pick_destination')),
  updateQuality: async (quality: string) => settingsSchema.parse(await invoke('update_quality', { quality })),
  playlist: async (url: string) => z.array(z.object({ title: z.string(), url: z.string() })).parse(await invoke('analyze_playlist', { url })),
  enqueue: async (analysisId: string, quality: string) => jobSchema.parse(await invoke('enqueue_download', { analysisId, quality })),
  cancel: async (id: string) => invoke<void>('cancel_job', { id }),
  retry: async (id: string) => jobSchema.parse(await invoke('retry_job', { id })),
  open: async (id: string) => invoke<void>('open_file', { id }),
  reveal: async (id: string) => invoke<void>('reveal_file', { id }),
  removeHistory: async (id: string) => invoke<void>('remove_history', { id }),
  subscribe: async (onState: () => void, onProgress: (progress: JobProgress) => void) => {
    const stopState = await listen('job-state-changed', onState);
    try {
      const stopProgress = await listen('job-progress', event => onProgress(progressSchema.parse(event.payload)));
      return () => { stopState(); stopProgress(); };
    } catch (error) {
      stopState();
      throw error;
    }
  },
};
