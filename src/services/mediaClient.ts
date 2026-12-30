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
  channel: z.string().nullable().default(null),
  duration_seconds: z.number().nullable(),
  formats: z.array(formatSchema),
  recommended_format_id: z.string().nullable(),
});
const selectionSchema = z.object({
  media_type: z.enum(['video', 'audio']), height: z.number().nullable(), fps: z.number().nullable(),
  dynamic_range: z.string().nullable(), bytes: z.number().nullable(), estimated: z.boolean(), has_audio: z.boolean(),
});
const playlistItemSchema = z.object({
  title: z.string(), url: z.string(), playlist_name: z.string(), playlist_url: z.string(),
  duration_seconds: z.number().nullable().default(null),
});
const transferSchema = z.object({
  done: z.number().nonnegative(), total: z.number().nonnegative().nullable(),
  speed: z.number().nonnegative().nullable(), estimated: z.boolean(),
  phase: z.string(), updated_at: z.number(),
});
const detailsSchema = z.object({
  size_bytes: z.number().nullable(), format: z.string().nullable(),
  media_type: z.enum(['video', 'audio']).nullable(), height: z.number().nullable(),
  fps: z.number().nullable(), bitrate_kbps: z.number().nullable(),
});
const jobSchema = z.object({
  id: z.string().uuid(),
  title: z.string(),
  state: z.enum(['queued', 'downloading', 'processing', 'verifying', 'completed', 'failed', 'canceled', 'interrupted']),
  path: z.string().nullable(),
  error: z.string().nullable(),
  created_at: z.string(),
  attempt: z.number().int().positive(),
  channel: z.string().nullable().default(null), channel_id: z.string().nullable().default(null),
  playlist_name: z.string().nullable().default(null), playlist_url: z.string().nullable().default(null),
  details: detailsSchema.nullable().default(null), transfer: transferSchema.nullable().default(null),
});
const settingsSchema = z.object({
  destination: z.string(),
  concurrency: z.number().int().min(1).max(5),
  theme: z.enum(['dark', 'light']),
  quality: z.string(),
});
const progressSchema = transferSchema.extend({ id: z.string().uuid() });
export type TransferProgress = z.infer<typeof transferSchema>;

export type MediaFormat = z.infer<typeof formatSchema>;
export type MediaInfo = z.infer<typeof mediaSchema>;
export type Selection = z.infer<typeof selectionSchema>;
export type PlaylistItem = z.infer<typeof playlistItemSchema>;
export type Job = z.infer<typeof jobSchema>;
export type Preferences = z.infer<typeof settingsSchema>;
export type JobProgress = z.infer<typeof progressSchema>;

export const mediaClient = {
  engineStatus: async () => z.record(z.string()).parse(await invoke('engine_status')),
  analyze: async (url: string) => mediaSchema.parse(await invoke('analyze_media', { url })),
  previewSelection: async (analysisId: string, quality: string) => selectionSchema.parse(await invoke('preview_selection', { analysisId, quality })),
  listJobs: async () => z.array(jobSchema).parse(await invoke('list_jobs')),
  getSettings: async () => settingsSchema.parse(await invoke('get_settings')),
  pickDestination: async () => z.string().nullable().parse(await invoke('pick_destination')),
  updateQuality: async (quality: string) => settingsSchema.parse(await invoke('update_quality', { quality })),
  playlist: async (url: string) => z.array(playlistItemSchema).parse(await invoke('analyze_playlist', { url })),
  enqueue: async (analysisId: string, quality: string, playlist?: { name: string; url: string }) => jobSchema.parse(await invoke('enqueue_download', { analysisId, quality, playlistName: playlist?.name ?? null, playlistUrl: playlist?.url ?? null })),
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
