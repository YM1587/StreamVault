import { useEffect, useRef, useState } from 'react';
import { ArrowLeft, ChevronDown, FolderOpen, Grid2X2, List, MoreHorizontal, Play, Plus, Search, X } from 'lucide-react';
import type { Job, TransferProgress } from '../services/mediaClient';
import { activeStates, collectionGroups, mediaDetails, transferSummary } from '../services/mediaDisplay';

export type WorkPage = 'Downloads' | 'Media Library';
export type JobActions = {
  onCancel: (id: string) => void; onRetry: (id: string) => void;
  onRemove: (id: string) => void; onOpen: (id: string) => void; onReveal: (id: string) => void;
  progress: Record<string, TransferProgress>;
};
const palettes = [['#283b5d','#a2875d'],['#473253','#8a79aa'],['#285460','#7e9973'],['#553c47','#bb855e'],['#34465f','#ad8a90'],['#4d4b35','#aaa77d']];
export function coverFor(title: string) {
  const hash = [...title].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7);
  const [a,b] = palettes[hash % palettes.length]; return `linear-gradient(135deg, ${a}, ${b})`;
}
export function JobCover({ title, large = false }: { title: string; large?: boolean }) {
  return <div className={'job-cover'+(large?' large':'')} style={{background:coverFor(title)}}><Play size={large?25:14}/></div>;
}
const statusLabels = { queued: 'Waiting', downloading: 'Connecting…', processing: 'Merging audio & video…', verifying: 'Checking file…', completed: 'Completed', failed: 'Failed', canceled: 'Canceled', interrupted: 'Interrupted' };
function Status({ state }: { state: Job['state'] }) { return <span className={'work-status '+state}><span className="status-dot"/>{statusLabels[state]}</span>; }
export function Transfer({ job, progress }: { job: Job; progress?: TransferProgress | null }) {
  const [now,setNow] = useState(Date.now());
  useEffect(()=>{if(job.state!=='downloading')return;const timer=window.setInterval(()=>setNow(Date.now()),1000);return()=>window.clearInterval(timer)},[job.state]);
  if(job.state!=='downloading')return <Status state={job.state}/>;
  const view=transferSummary(progress,now);
  return <div className="transfer-details" aria-label="Download progress">
    <div className="transfer-numbers"><span>{view.size}</span><span>{view.speed}</span><strong>{view.percent==null?'—':`${view.percent}%`}</strong></div>
    {view.phase&&<span className="transfer-phase">{view.phase}{progress?.estimated?' · estimated size':''}</span>}
    <div className={'progress-track'+(view.percent==null?' indeterminate':'')} role="progressbar" aria-label={`${view.phase || 'Media'} transfer`} aria-valuenow={view.percent??undefined} aria-valuemin={0} aria-valuemax={100}><span style={{width:view.percent==null?'25%':`${view.percent}%`}}/></div>
  </div>;
}
function ActionMenu({ job, actions }: { job: Job; actions: JobActions }) {
  const [open,setOpen]=useState(false);const wrap=useRef<HTMLDivElement>(null);
  useEffect(()=>{
    if(!open)return;
    const onPointer=(event:PointerEvent)=>{if(!wrap.current?.contains(event.target as Node))setOpen(false)};
    const onKey=(event:KeyboardEvent)=>{if(event.key==='Escape')setOpen(false)};
    document.addEventListener('pointerdown',onPointer);document.addEventListener('keydown',onKey);
    return()=>{document.removeEventListener('pointerdown',onPointer);document.removeEventListener('keydown',onKey)};
  },[open]);
  return <div className="action-wrap" ref={wrap}><button className="small-icon" onClick={()=>setOpen(!open)} aria-label={`Actions for ${job.title}`} aria-expanded={open}><MoreHorizontal size={16}/></button>{open&&<div className="action-menu" role="menu">
    {['queued','downloading','processing'].includes(job.state)&&<button role="menuitem" onClick={()=>{actions.onCancel(job.id);setOpen(false)}}>Cancel download</button>}
    {['failed','canceled','interrupted'].includes(job.state)&&<button role="menuitem" onClick={()=>{actions.onRetry(job.id);setOpen(false)}}>Retry</button>}
    {job.state==='completed'&&<><button role="menuitem" onClick={()=>{actions.onOpen(job.id);setOpen(false)}}>Open file</button><button role="menuitem" onClick={()=>{actions.onReveal(job.id);setOpen(false)}}>Show in folder</button></>}
    {!activeStates.has(job.state)&&<button role="menuitem" onClick={()=>{actions.onRemove(job.id);setOpen(false)}}>Remove from list</button>}
  </div>}</div>;
}
function Description({ job }: { job: Job }) {
  return <><small className="file-details">{mediaDetails(job)}</small><small className="channel-name">{job.channel||'Unknown channel'}{job.playlist_name?` · ${job.playlist_name}`:''}</small>{job.state==='failed'&&job.error&&<small className="job-error">{job.error}</small>}</>;
}
function DownloadRow({ job, actions }: { job: Job; actions: JobActions }) {
  const [expanded,setExpanded]=useState(false);
  return <div className="download-entry"><div className="media-download-row">
    <button className="row-media" onClick={()=>setExpanded(!expanded)} aria-expanded={expanded}><JobCover title={job.title}/><span><strong title={job.title}>{job.title}</strong><Description job={job}/></span><ChevronDown className={expanded?'rotated':''} size={14}/></button>
    <Transfer job={job} progress={actions.progress[job.id]||job.transfer}/><ActionMenu job={job} actions={actions}/>
  </div>{expanded&&<div className="row-details"><div><span className="label">Saved file</span><span className="mono">{job.path||'Not saved yet'}</span></div><div><span className="label">Added</span><span>{new Date(`${job.created_at}Z`).toLocaleString()}</span></div></div>}</div>;
}
function Empty({ onNew }: { onNew: () => void }) { return <div className="work-empty"><strong>No matching media</strong><button className="button" onClick={onNew}><Plus size={14}/>New Download</button></div>; }
export function WorkViews({ page, jobs, actions, onNew }: { page: WorkPage; jobs: Job[]; actions: JobActions; onNew: () => void }) {
  const [filter,setFilter]=useState('');const [tab,setTab]=useState('All');const [grid,setGrid]=useState(true);const [groupId,setGroupId]=useState<string|null>(null);
  const library=page==='Media Library';
  const tabs=library?['All','Video','Audio','Playlists','Channels']:['All','Active','Completed','Failed','Canceled'];
  const base=jobs.filter(job=>(!library||job.state==='completed'||activeStates.has(job.state))&&`${job.title} ${job.channel||''} ${job.playlist_name||''}`.toLowerCase().includes(filter.toLowerCase()));
  const grouped=library&&(tab==='Playlists'||tab==='Channels');
  const groups=grouped?collectionGroups(base,tab as 'Playlists'|'Channels'):[];
  const group=groups.find(item=>item.id===groupId);
  const matching=grouped?(group?.jobs||[]):base.filter(job=>{
    if(tab==='All')return true;
    if(library)return job.details?.media_type===tab.toLowerCase();
    if(tab==='Failed')return job.state==='failed'||job.state==='interrupted';
    return tab==='Active'?activeStates.has(job.state):job.state===tab.toLowerCase();
  });
  return <div className="work-page">
    <div className="work-heading"><div><h1>{page}</h1></div><div className="work-heading-actions"><div className="work-search"><Search size={14}/><input type="search" value={filter} onChange={e=>setFilter(e.target.value)} placeholder="Filter media or channel" aria-label="Filter media or channel"/>{filter&&<button onClick={()=>setFilter('')} aria-label="Clear filter"><X size={13}/></button>}</div><button className="button primary" onClick={onNew}><Plus size={14}/>New Download</button></div></div>
    <div className="work-tabs" role="tablist" aria-label={library?'Media categories':'Download status'}>{tabs.map(label=><button key={label} role="tab" aria-selected={tab===label} className={tab===label?'selected':''} onClick={()=>{setTab(label);setGroupId(null)}}>{label}</button>)}</div>
    {library&&<div className="library-tools"><span>{group?<button className="back-group" onClick={()=>setGroupId(null)}><ArrowLeft size={14}/>{group.name}</button>:grouped?`${groups.length} ${tab.toLowerCase()}`:`${matching.length} files`}</span><div><button className={!grid?'selected':''} onClick={()=>setGrid(false)} aria-label="List view"><List size={15}/></button><button className={grid?'selected':''} onClick={()=>setGrid(true)} aria-label="Grid view"><Grid2X2 size={15}/></button></div></div>}
    {grouped&&!group?<div className="collection-grid">{groups.map(item=><button className="collection-card" key={item.id} onClick={()=>setGroupId(item.id)}><FolderOpen size={24}/><strong>{item.name}</strong><span>{item.jobs.length} files</span></button>)}{!groups.length&&<Empty onNew={onNew}/>}</div>:library&&grid?<div className="library-grid">{matching.map(job=><div className="library-card" key={job.id}><JobCover title={job.title} large/><div><strong title={job.title}>{job.title}</strong><Description job={job}/></div><div className="library-transfer"><Transfer job={job} progress={actions.progress[job.id]||job.transfer}/></div><div className="library-actions">{job.state==='completed'&&<><button className="button" onClick={()=>actions.onOpen(job.id)}><Play size={13}/>Open</button><button className="button ghost" onClick={()=>actions.onReveal(job.id)} aria-label={`Show ${job.title} in folder`}><FolderOpen size={14}/></button></>}<ActionMenu job={job} actions={actions}/></div></div>)}{!matching.length&&<Empty onNew={onNew}/>}</div>:<div className="download-table">{matching.map(job=><DownloadRow key={job.id} job={job} actions={actions}/>)}{!matching.length&&<Empty onNew={onNew}/>}</div>}
  </div>;
}
export function RecentActivity({ jobs, actions }: { jobs: Job[]; actions: JobActions }) {
  return <div className="card recent-list">{jobs.length?jobs.slice(0,6).map(job=><DownloadRow key={job.id} job={job} actions={actions}/>):<div className="work-empty compact"><strong>No downloads yet</strong></div>}</div>;
}
