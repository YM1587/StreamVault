import { useEffect, useRef, useState } from 'react';
import { mediaClient, type MediaInfo, type PlaylistItem, type Selection } from '../services/mediaClient';
import type { LinkKind } from '../services/linkKind';
import { formatDuration, selectionSummary } from '../services/mediaDisplay';
import { JobCover } from './WorkViews';
import { errorText } from '../services/errorText';

export type Preview =
  | { kind: 'choose' }
  | { kind: 'video'; media: MediaInfo; source: string }
  | { kind: 'playlist'; items: PlaylistItem[]; selected: Set<number> };

type Props = {
  preview: Preview; quality: string; disabled: boolean;
  onChoose: (kind: LinkKind) => void; onSelect: (selected: Set<number>) => void;
  onDownload: () => void; onCancel: () => void;
};

export function DownloadPreview(props: Props) {
  const { preview } = props;
  return <section className="card preview-card" aria-label="Download preview"><div className="body">
    {preview.kind === 'choose' && <Choice {...props}/>}
    {preview.kind === 'video' && <VideoPreview {...props} media={preview.media}/>}
    {preview.kind === 'playlist' && <PlaylistPreview {...props} items={preview.items} selected={preview.selected}/>}
  </div></section>;
}

// Focus the main action so Enter continues without reaching for the mouse.
function useFocus() {
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => button.current?.focus(), []);
  return button;
}

function Choice({ onChoose, onCancel, disabled }: Props) {
  const first = useFocus();
  return <><div className="preview-text"><h2>This video is part of a playlist</h2><p>What do you want to download?</p></div>
    <div className="preview-actions"><button onClick={onCancel}>Cancel</button><button onClick={() => onChoose('playlist')} disabled={disabled}>Whole playlist</button><button ref={first} className="primary" onClick={() => onChoose('video')} disabled={disabled}>Just this video</button></div></>;
}

function VideoPreview({ media, quality, disabled, onDownload, onCancel }: Props & { media: MediaInfo }) {
  const [result, setResult] = useState<{ quality: string; selection?: Selection; error?: string } | null>(null);
  const button = useFocus();
  useEffect(() => {
    let current = true;
    mediaClient.previewSelection(media.analysis_id, quality)
      .then(selection => { if (current) setResult({ quality, selection }); })
      .catch(error => { if (current) setResult({ quality, error: errorText(error) }); });
    return () => { current = false; };
  }, [media.analysis_id, quality]);
  const shown = result?.quality === quality ? result : null;
  // Expired details are read again when the download starts.
  const expired = !!shown?.error?.includes('Analysis expired');
  const problem = shown?.error && !expired ? shown.error : null;
  return <><div className="preview-main"><JobCover title={media.title} large/><div className="preview-text">
    <h2 title={media.title}>{media.title}</h2>
    <p>{[media.channel, media.source, formatDuration(media.duration_seconds)].filter(Boolean).join(' · ')}</p>
    {problem ? <p className="preview-problem" role="alert">{problem}. Choose another option above.</p>
      : <p>{shown?.selection ? selectionSummary(shown.selection) : expired ? 'Size will be checked again' : 'Checking size…'}{shown?.selection && !shown.selection.has_audio ? ' · No sound available' : ''}</p>}
  </div></div>
  <div className="preview-actions"><button onClick={onCancel} disabled={disabled}>Cancel</button><button ref={button} className="primary" onClick={onDownload} disabled={disabled || !!problem}>Download</button></div></>;
}

function PlaylistPreview({ items, selected, quality, disabled, onSelect, onDownload, onCancel }: Props & { items: PlaylistItem[]; selected: Set<number> }) {
  const button = useFocus();
  const toggle = (index: number) => {
    const next = new Set(selected);
    if (!next.delete(index)) next.add(index);
    onSelect(next);
  };
  return <><div className="preview-text"><h2>{items[0]?.playlist_name}</h2></div>
    <div className="preview-tools"><span role="status">{selected.size} of {items.length} selected</span><button onClick={() => onSelect(new Set(items.keys()))} disabled={disabled}>Select all</button><button onClick={() => onSelect(new Set())} disabled={disabled}>Select none</button></div>
    <ul className="preview-list">{items.map((item, index) => <li key={index}><label><input type="checkbox" checked={selected.has(index)} onChange={() => toggle(index)} disabled={disabled}/><span title={item.title}>{item.title}</span>{item.duration_seconds != null && <small className="mono">{formatDuration(item.duration_seconds)}</small>}</label></li>)}</ul>
    <div className="preview-actions"><button onClick={onCancel} disabled={disabled}>Cancel</button><button ref={button} className="primary" onClick={onDownload} disabled={disabled || !selected.size}>Download {selected.size} {quality === 'audio' ? 'audio file' : 'video'}{selected.size === 1 ? '' : 's'}</button></div></>;
}
