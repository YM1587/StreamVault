import { useMemo, useState } from 'react';
import { ChevronDown, Download, FolderOpen, Grid2X2, List, MoreHorizontal, Play, Plus, RotateCcw, Search, X } from 'lucide-react';
import type { Job } from '../services/mediaClient';

export type WorkPage = 'Downloads' | 'Queue' | 'Media Library' | 'History';
export type JobActions = {
  onCancel: (id: string) => void;
  onRetry: (id: string) => void;
  onRemove: (id: string) => void;
  onOpen: (id: string) => void;
  onReveal: (id: string) => void;
  progress: Record<string, { done: number; total: number | null }>;
};
const activeStates = new Set(['queued', 'downloading', 'processing', 'verifying']);
const terminalStates = new Set(['completed', 'failed', 'canceled', 'interrupted']);
const palettes = [
  ['#283b5d', '#a2875d'], ['#473253', '#8a79aa'], ['#285460', '#7e9973'],
  ['#553c47', '#bb855e'], ['#34465f', '#ad8a90'], ['#4d4b35', '#aaa77d'],
];
export function coverFor(title: string) {
  const hash = [...title].reduce((n, char) => (n * 31 + char.charCodeAt(0)) >>> 0, 7);
  const [start, end] = palettes[hash % palettes.length];
  return `linear-gradient(135deg, ${start}, ${end})`;
}
const formatSize = (bytes: number) => bytes >= 1073741824 ? `${(bytes / 1073741824).toFixed(1)} GB` : `${(bytes / 1048576).toFixed(1)} MB`;
const percent = (job: Job, progress: JobActions['progress']) => {
  if (job.state === 'completed') return 100;
  const value = progress[job.id];
  return value?.total ? Math.min(100, Math.round(value.done / value.total * 100)) : 0;
};
function JobCover({ title, large = false }: { title: string; large?: boolean }) {
  return <div className={'job-cover' + (large ? ' large' : '')} style={{ background: coverFor(title) }}><Play size={large ? 25 : 14} /></div>;
}
function Status({ state }: { state: Job['state'] }) { return <span className={'work-status ' + state}><span className="status-dot" />{state}</span>; }
function ActionMenu({ job, actions }: { job: Job; actions: JobActions }) {
  const [open, setOpen] = useState(false);
  return <div className="action-wrap"><button className="small-icon" onClick={() => setOpen(!open)} aria-label={`Actions for ${job.title}`} aria-expanded={open}><MoreHorizontal size={16} /></button>{open && <div className="action-menu" role="menu">
    {['queued', 'downloading'].includes(job.state) && <button role="menuitem" onClick={() => { actions.onCancel(job.id); setOpen(false); }}>Cancel download</button>}
    {['failed', 'canceled', 'interrupted'].includes(job.state) && <button role="menuitem" onClick={() => { actions.onRetry(job.id); setOpen(false); }}>Retry</button>}
    {job.state === 'completed' && <><button role="menuitem" onClick={() => { actions.onOpen(job.id); setOpen(false); }}>Open file</button><button role="menuitem" onClick={() => { actions.onReveal(job.id); setOpen(false); }}>Reveal in folder</button></>}
    {terminalStates.has(job.state) && <button role="menuitem" onClick={() => { actions.onRemove(job.id); setOpen(false); }}>Remove from history</button>}
  </div>}</div>;
}
function DownloadRow({ job, actions, showTransfer }: { job: Job; actions: JobActions; showTransfer: boolean }) {
  const [expanded, setExpanded] = useState(false);
  const value = actions.progress[job.id];
  const pct = percent(job, actions.progress);
  return <div className="download-entry"><div className="download-row">
    <button className="row-media" onClick={() => setExpanded(!expanded)} aria-expanded={expanded}><JobCover title={job.title} /><span><strong title={job.title}>{job.title}</strong><small title={job.path || job.error || ''}>{job.path || job.error || `Attempt ${job.attempt}`}</small></span><ChevronDown className={expanded ? 'rotated' : ''} size={14} /></button>
    <div className="progress-cell"><div><Status state={job.state} />{activeStates.has(job.state) && <span className="mono muted">{pct}%</span>}</div>{activeStates.has(job.state) && <div className="progress-track"><span style={{ width: `${pct}%` }} /></div>}</div>
    {showTransfer && <span className="mono muted">{job.state === 'completed' ? '' : value?.total ? formatSize(value.total) : '—'}</span>}<ActionMenu job={job} actions={actions} />
  </div>{expanded && <div className="row-details"><div><span className="label">Destination</span><span className="mono">{job.path || 'Available when the download completes'}</span></div><div><span className="label">Created</span><span className="mono">{new Date(`${job.created_at}Z`).toLocaleString()}</span></div>{job.error && <div><span className="label">Error</span><span>{job.error}</span></div>}</div>}</div>;
}
function Empty({ title, text, onNew }: { title: string; text: string; onNew: () => void }) { return <div className="work-empty"><strong>{title}</strong><span>{text}</span><button className="button" onClick={onNew}><Plus size={14} />New Download</button></div>; }
export function WorkViews({ page, jobs, actions, onNew }: { page: WorkPage; jobs: Job[]; actions: JobActions; onNew: () => void }) {
  const [filter, setFilter] = useState('');
  const [tab, setTab] = useState('All');
  const [grid, setGrid] = useState(true);
  const tabs = ['All', 'Active', 'Completed', 'Failed', 'Canceled'];
  const matching = useMemo(() => jobs.filter(job => {
    if (page === 'Queue' && !activeStates.has(job.state)) return false;
    if (page === 'Media Library' && job.state !== 'completed') return false;
    if (page === 'History' && !terminalStates.has(job.state)) return false;
    if (page === 'Downloads' && tab !== 'All') {
      if (tab === 'Active' && !activeStates.has(job.state)) return false;
      if (tab !== 'Active' && job.state !== tab.toLowerCase()) return false;
    }
    return job.title.toLowerCase().includes(filter.toLowerCase());
  }), [jobs, page, tab, filter]);
  const showTransfer = matching.some(job => job.state !== 'completed');
  const counts = (label: string) => jobs.filter(job => label === 'All' || label === 'Active' && activeStates.has(job.state) || job.state === label.toLowerCase()).length;
  const summary = page === 'Queue' ? `${matching.length} waiting or in progress` : page === 'Media Library' ? `${matching.length} verified files` : page === 'History' ? `${matching.length} records` : `${matching.length} downloads`;
  return <div className="work-page">
    <div className="work-heading"><div><h1>{page}</h1><p>{summary}</p></div><div className="work-heading-actions"><div className="work-search"><Search size={14} /><input type="search" value={filter} onChange={e => setFilter(e.target.value)} placeholder="Filter by title" aria-label="Filter by title" />{filter && <button onClick={() => setFilter('')} aria-label="Clear filter"><X size={13} /></button>}</div><button className="button primary" onClick={onNew}><Plus size={14} />New Download</button></div></div>
    {page === 'Downloads' && <div className="work-tabs" role="tablist" aria-label="Download status">{tabs.map(label => <button key={label} role="tab" aria-selected={tab === label} className={tab === label ? 'selected' : ''} onClick={() => setTab(label)}>{label}<span>{counts(label)}</span></button>)}</div>}
    {page === 'Queue' && <div className="queue-summary"><div><span className="label">Active</span><strong>{matching.filter(job => job.state !== 'queued').length}</strong></div><div><span className="label">Waiting</span><strong>{matching.filter(job => job.state === 'queued').length}</strong></div><div><span className="label">Concurrency</span><strong>Managed by desktop settings</strong></div></div>}
    {page === 'Media Library' && <div className="library-tools"><span className="label">Verified local media</span><div><button className={!grid ? 'selected' : ''} onClick={() => setGrid(false)} aria-label="List view"><List size={15} /></button><button className={grid ? 'selected' : ''} onClick={() => setGrid(true)} aria-label="Grid view"><Grid2X2 size={15} /></button></div></div>}
    {page === 'Media Library' && grid ? <div className="library-grid">{matching.map(job => <div className="library-card" key={job.id}><JobCover title={job.title} large /><div><strong title={job.title}>{job.title}</strong><span className="mono muted" title={job.path || ''}>{job.path || 'Verified download'}</span></div><div className="library-actions"><button className="button" onClick={() => actions.onOpen(job.id)}><Download size={13} />Open</button><button className="button ghost" onClick={() => actions.onReveal(job.id)} aria-label={`Reveal ${job.title}`}><FolderOpen size={14} /></button></div></div>)}{!matching.length && <Empty title="No media in your library" text="Completed and verified downloads appear here." onNew={onNew} />}</div> : <div className={"download-table simplified" + (showTransfer ? " with-transfer" : "")}><div className="download-head"><span>Media</span><span>Status</span>{showTransfer && <span>Size</span>}<span /></div>{matching.map(job => <DownloadRow key={job.id} job={job} actions={actions} showTransfer={showTransfer} />)}{!matching.length && <Empty title={page === 'Queue' ? 'Nothing waiting' : page === 'History' ? 'No history yet' : page === 'Downloads' && filter ? 'Nothing matches this view' : 'No downloads yet'} text={page === 'Queue' ? 'Analyze a link on Overview to add a download.' : 'Start with a link on the Overview page.'} onNew={onNew} />}</div>}
  </div>;
}

export function RecentActivity({ jobs, actions }: { jobs: Job[]; actions: JobActions }) {
  return <div className="card recent-list">{!jobs.length ? <div className="work-empty compact"><strong>No downloads yet</strong><span>Analyze a link above and it will appear here.</span></div> : jobs.slice(0, 6).map(job => {
    const value = actions.progress[job.id];
    const pct = percent(job, actions.progress);
    return <div className="recent-row" key={job.id}><JobCover title={job.title} /><strong title={job.title}>{job.title}</strong><span className="mono muted">{job.state === 'completed' ? '' : value?.total ? formatSize(value.total) : '—'}</span>{activeStates.has(job.state) ? <><div className="progress-track"><span style={{ width: `${pct}%` }} /></div><span className="mono muted">{pct}%</span></> : <><span /><span /></>}<Status state={job.state} /><ActionMenu job={job} actions={actions} /></div>;
  })}</div>;
}
