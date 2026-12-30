import React, { useEffect, useRef, useState } from 'react';
import { readText } from '@tauri-apps/plugin-clipboard-manager';
import { createRoot } from 'react-dom/client';
import { mediaClient, type Job, type MediaInfo, type Preferences, type TransferProgress } from './services/mediaClient';
import { queueLinks, type BatchProgress } from './services/downloadBatch';
import { Clipboard, Download, Folder, LayoutDashboard, PanelLeft, Settings, ShieldCheck, X, Clapperboard, Files } from 'lucide-react';
import { RecentActivity, WorkViews, type WorkPage } from './components/WorkViews';
import { AboutView, DiagnosticsView, SettingsView, UnavailablePage } from './components/SupplementalViews';
import { QualitySelect } from './components/QualitySelect';
import { DownloadPreview, type Preview } from './components/DownloadPreview';
import { linkKind, type LinkKind } from './services/linkKind';
import { errorText } from './services/errorText';
import './style.css';

type Page = 'Overview'|'Downloads'|'Playlists'|'Media Library'|'Converter'|'Settings';
const nav: [Page,React.ComponentType<{size?:number}>][] = [['Overview',LayoutDashboard],['Downloads',Download],['Playlists',Files],['Media Library',Folder],['Converter',Clapperboard],['Settings',Settings]];
function App(){
 const [preferences,setPreferences]=useState<Preferences|null>(null);
 const [progress,setProgress]=useState<Record<string,TransferProgress>>({});
 const [collapsed,setCollapsed]=useState(false);
 const [page,setPage]=useState<Page>('Overview');
 const [settingsTab,setSettingsTab]=useState<'Downloads'|'Diagnostics'|'About'>('Downloads');
 const [downloadType,setDownloadType]=useState<'video'|'audio'>(()=>localStorage.getItem('streamvault.downloadType')==='audio'?'audio':'video');
 const [url,setUrl]=useState('');
 const [jobs,setJobs]=useState<Job[]>([]);
 const [health,setHealth]=useState<Record<string,string>>({});
 const [busy,setBusy]=useState(false);
 const [saving,setSaving]=useState(false);
 const [error,setError]=useState('');
 const [batch,setBatch]=useState<BatchProgress|null>(null);
 const [preview,setPreview]=useState<Preview|null>(null);
 const [reading,setReading]=useState(false);
 const readRequest=useRef(0);
 const stopBatch=useRef(false);
 const inFlight=useRef(false);
 const inDesktop='__TAURI_INTERNALS__' in window;
 // Answers can arrive out of order; an older list must not replace a newer one.
 const listRequest=useRef(0);const shownList=useRef(0);
 const refresh=()=>{
   const request=++listRequest.current;
   return mediaClient.listJobs().then(list=>{if(request>shownList.current){shownList.current=request;setJobs(list)}}).catch(e=>setError(errorText(e)));
 };
 useEffect(()=>{
   document.documentElement.dataset.theme='dark';
   if(!inDesktop)return;
   refresh();
   mediaClient.engineStatus().then(setHealth).catch(e=>setError(errorText(e)));
   mediaClient.getSettings().then(async settings=>{
     if(settings.quality==='audio'){
       setDownloadType('audio');localStorage.setItem('streamvault.downloadType','audio');
       setPreferences(await mediaClient.updateQuality('best'));
     }else setPreferences(settings);
   }).catch(e=>setError(errorText(e)));
   let mounted=true;let unsubscribe:(()=>void)|undefined;
   mediaClient.subscribe(refresh,event=>setProgress(p=>({...p,[event.id]:event}))).then(stop=>{if(mounted)unsubscribe=stop;else stop()}).catch(e=>setError(errorText(e)));
   return()=>{mounted=false;unsubscribe?.()};
 },[]);
 useEffect(()=>{const onKey=(event:KeyboardEvent)=>{if((event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='b'){event.preventDefault();setCollapsed(value=>!value)}};window.addEventListener('keydown',onKey);return()=>window.removeEventListener('keydown',onKey)},[]);
 const changeQuality=async(quality:string)=>{
   setSaving(true);setError('');
   try{setPreferences(await mediaClient.updateQuality(quality))}catch(e){setError(errorText(e))}finally{setSaving(false)}
 };
 const chooseDownloadType=(type:'video'|'audio')=>{setDownloadType(type);localStorage.setItem('streamvault.downloadType',type)};
 const quality=downloadType==='audio'?'audio':preferences?.quality==='audio'?'best':preferences?.quality||'best';
 // Results of an abandoned read are ignored; the backend stops reading by itself.
 const cancelReading=()=>{readRequest.current++;setReading(false)};
 const changeUrl=(value:string)=>{cancelReading();setPreview(null);setUrl(value)};
 const openLink=async(choice?:LinkKind)=>{
   if(inFlight.current||!preferences)return;
   setError('');setBatch(null);setPreview(null);
   const source=url.trim();
   const kind=choice||(page==='Playlists'?'playlist':linkKind(source));
   if(kind==='choose'){setPreview({kind});return}
   const request=++readRequest.current;setReading(true);
   try{
     if(kind==='playlist'){
       const items=await mediaClient.playlist(source);
       if(request===readRequest.current)setPreview({kind,items,selected:new Set(items.keys())});
     }else{
       const media=await mediaClient.analyze(source);
       if(request===readRequest.current)setPreview({kind,media,source});
     }
   }catch(e){if(request===readRequest.current)setError(errorText(e))}
   finally{if(request===readRequest.current)setReading(false)}
 };
 const openOnEnter=(event:React.KeyboardEvent)=>{
   if(event.key!=='Enter')return;
   // The preview takes focus at once; without this the same key press would click its button.
   event.preventDefault();
   if(!event.repeat&&inDesktop&&!busy&&!reading&&!saving&&url.trim())void openLink();
 };
 const addVideo=async(media:MediaInfo,source:string)=>{
   try{await mediaClient.enqueue(media.analysis_id,quality)}
   catch(e){
     // The preview may have been open longer than the backend keeps its details.
     if(!String(e).includes('Analysis expired'))throw e;
     await mediaClient.enqueue((await mediaClient.analyze(source)).analysis_id,quality);
   }
   setBatch({total:1,processed:1,queued:1,failures:[]});
 };
 const startDownload=async()=>{
   if(inFlight.current||!preview||preview.kind==='choose')return;
   inFlight.current=true;setBusy(true);setError('');setBatch(null);stopBatch.current=false;
   try{
     if(preview.kind==='video')await addVideo(preview.media,preview.source);
     else{
       const items=preview.items.filter((_,index)=>preview.selected.has(index));
       setPreview(null);setBatch({total:items.length,processed:0,queued:0,failures:[]});
       await queueLinks(items,quality,setBatch,()=>stopBatch.current);
     }
     setPreview(null);setUrl('');
     await refresh();
   }catch(e){setError(errorText(e))}finally{setBusy(false);inFlight.current=false}
 };
 const pasteLink=async()=>{
   setError('');
   try{
     const text=(inDesktop?await readText():await navigator.clipboard.readText()).trim();
     if(!text){setError('Clipboard has no text link.');return}
     changeUrl(text);
   }catch{setError('StreamVault could not read the clipboard. Click the link field and paste with the keyboard instead.')}
 };
 const pickDestination=async()=>{try{const chosen=await mediaClient.pickDestination();if(chosen)setPreferences(p=>p?{...p,destination:chosen}:null)}catch(e){setError(errorText(e))}};
 // Tauri replaces window.confirm with a version that answers later, so it must be awaited.
 const removeRecord=async(id:string)=>{try{if(!await window.confirm('Remove this item from the list? The downloaded file will stay on your computer.'))return;await mediaClient.removeHistory(id)}catch(e){setError(errorText(e))}await refresh()};
 // Refresh after a refusal too: it usually means the row on screen is out of date.
 const retry=async(id:string)=>{setProgress(({[id]:_previous,...rest})=>rest);try{await mediaClient.retry(id)}catch(e){setError(errorText(e))}await refresh()};
 const cancel=async(id:string)=>{try{await mediaClient.cancel(id)}catch(e){setError(errorText(e))}await refresh()};
 const runHealth=async()=>{try{setHealth(await mediaClient.engineStatus())}catch(e){setError(errorText(e))}};
 const fileAction=async(command:'open_file'|'reveal_file',id:string)=>{try{await (command==='open_file'?mediaClient.open(id):mediaClient.reveal(id))}catch(e){setError(errorText(e))}};
 const active=jobs.filter(j=>['queued','downloading','processing','verifying'].includes(j.state)).length;
 const actions={onRemove:removeRecord,onRetry:retry,onOpen:(id:string)=>fileAction('open_file',id),onReveal:(id:string)=>fileAction('reveal_file',id),onCancel:cancel,progress};
 const art=(i:number)=>{const colors=[['#0f6258','#d7aa46'],['#193353','#ec9a6b'],['#192b32','#e6dfb7'],['#824335','#e8c597'],['#1a5f57','#97d8b8'],['#232845','#d7a833']];const [a,b]=colors[i%colors.length];const patterns=[`repeating-radial-gradient(circle at 50% 50%, ${a} 0 4px, ${b} 5px 8px, ${a} 9px 12px)`,`repeating-linear-gradient(0deg, ${a} 0 9px, ${b} 9px 18px)`,`conic-gradient(${a} 25%, ${b} 0 50%, ${a} 0 75%, ${b} 0) 0 0 / 28px 28px`,`radial-gradient(circle at 55% 43%, ${b} 0 25%, transparent 26%), linear-gradient(135deg, ${a}, #101b22)`,`linear-gradient(145deg, transparent 0 50%, ${b} 51% 72%, transparent 73%), linear-gradient(35deg, ${a}, #14212e)`,`repeating-linear-gradient(120deg, ${a} 0 12px, ${b} 12px 18px, #161f31 18px 30px)`];return patterns[i%patterns.length]}; return <div className="app">
   <div className="wall" aria-hidden="true"><div className="wallgrid">{Array.from({length:180},(_,i)=><span key={i} style={{background:art(i),gridRow:i%8===0?'span 2':undefined}}/>)}</div></div>
   <aside className={'side glass'+(collapsed?' collapsed':'')}>
     <div className="group">WORKSPACE</div>
     {nav.map(([name,Icon])=><React.Fragment key={name}>{(name==='Media Library'||name==='Converter'||name==='Settings')&&<div className="group">{name==='Settings'?'SYSTEM':name==='Converter'?'TOOLS':'LIBRARY'}</div>}<button className={'nav '+(page===name?'on':'')} onClick={()=>setPage(name)}><Icon size={16}/><span className="nav-label-text">{name}</span>{name==='Downloads'&&active>0&&<span className="count">{active}</span>}</button></React.Fragment>)}
     <button className="nav collapse-control" onClick={()=>setCollapsed(!collapsed)} aria-label={collapsed?'Expand sidebar':'Collapse sidebar'}><PanelLeft size={16}/><span>Collapse</span></button>
   </aside>
   <div className="main"><header className="titlebar glass"><span className="titlebrand"><span className="mark"><Download size={15}/></span><strong>StreamVault</strong><span className="slash">/</span><b>{page}</b></span></header>
   <section className="content">
     {!inDesktop&&<div className="preview-note">Open the desktop app to download.</div>}
     {error&&<div className="alert" role="alert">{error}<button onClick={()=>setError('')}>Dismiss</button></div>}
     {reading&&<div className="batch-status" role="status"><span>Reading link…</span><button onClick={cancelReading}>Cancel</button></div>}
     {(busy||batch)&&<div className="batch-status" role="status">
       <span>{busy?(batch?`Adding ${batch.processed} of ${batch.total}…`:'Adding…'):`${batch?.queued} added${batch&&batch.processed<batch.total?' · stopped':''}`}</span>
       {busy&&batch&&<button onClick={()=>{stopBatch.current=true}}>Stop adding</button>}
       {!busy&&<button onClick={()=>setBatch(null)} aria-label="Dismiss download summary"><X size={14}/></button>}
       {!!batch?.failures.length&&<details><summary>{batch.failures.length} could not be added</summary>{batch.failures.map((failure,index)=><p key={index}>{failure.title}: {failure.error}</p>)}</details>}
     </div>}
     {(page==='Overview'||page==='Playlists')&&<>
       <div className="simple-heading"><h1>{page==='Playlists'?'Playlists':'Download a video'}</h1></div>
       <div className="card download-composer"><div className="body">
         <div className="row url-row"><div className="url-input-wrap"><input id="url" aria-label={page==='Playlists'?'Playlist link':'Video or playlist link'} value={url} onChange={e=>changeUrl(e.target.value)} disabled={busy} onKeyDown={openOnEnter} placeholder={page==='Playlists'?'Paste a playlist link':'Paste a video or playlist link'}/>
           <button className="paste-in-input" onClick={pasteLink} disabled={busy} aria-label="Paste link from clipboard"><Clipboard size={14}/> Paste</button></div>
           <button className="icon-button" onClick={()=>changeUrl('')} disabled={!url||busy} aria-label="Clear link"><X size={15}/></button>
           <button className="primary" onClick={()=>void openLink()} disabled={!inDesktop||!preferences||busy||reading||saving||!url.trim()}>{busy?'Adding…':reading?'Reading…':'Continue'}</button>
         </div>
         <div className="download-defaults"><label className="saved-quality">Download as<select value={downloadType} onChange={event=>chooseDownloadType(event.target.value as 'video'|'audio')} disabled={busy}><option value="video">Video</option><option value="audio">Audio only</option></select></label><QualitySelect value={preferences?.quality||'best'} onChange={changeQuality} disabled={!inDesktop||!preferences||busy||saving} audioOnly={downloadType==='audio'}/><button className="destination-choice" onClick={pickDestination} disabled={!inDesktop||busy} title={preferences?.destination}><Folder size={14}/><span>{preferences?.destination?.split(/[\\/]/).filter(Boolean).pop()||'Save folder'}</span></button>{saving&&<span className="muted">Saving…</span>}</div>
       </div></div>
       {preview&&<DownloadPreview preview={preview} quality={quality} disabled={busy||saving} onChoose={kind=>void openLink(kind)} onSelect={selected=>setPreview(p=>p?.kind==='playlist'?{...p,selected}:p)} onDownload={()=>void startDownload()} onCancel={()=>setPreview(null)}/>}
       <div className="sectiontitle"><h2>Recent downloads</h2><button onClick={()=>setPage('Downloads')}>View all →</button></div><RecentActivity jobs={jobs.slice(0,6)} actions={actions}/>
     </>}
     {(['Downloads','Media Library'] as Page[]).includes(page)&&<WorkViews key={page} page={page as WorkPage} jobs={jobs} actions={actions} onNew={()=>{setPage('Overview');requestAnimationFrame(()=>document.getElementById('url')?.focus())}}/>}
     {page==='Converter'&&<UnavailablePage kind="Converter"/>}
     {page==='Settings'&&<><div className="work-tabs settings-tabs" role="tablist" aria-label="Settings sections">{(['Downloads','Diagnostics','About'] as const).map(section=><button key={section} role="tab" aria-selected={settingsTab===section} className={settingsTab===section?'selected':''} onClick={()=>setSettingsTab(section)}>{section}</button>)}</div>
       {settingsTab==='Downloads'&&<SettingsView preferences={preferences} onQuality={changeQuality} onPickDestination={pickDestination} desktop={inDesktop} busy={busy||saving}/>}
       {settingsTab==='Diagnostics'&&<DiagnosticsView health={health} error={error} onRun={runHealth} desktop={inDesktop}/>}
       {settingsTab==='About'&&<AboutView version={health.version} active={active} onDiagnostics={()=>setSettingsTab('Diagnostics')}/>}
     </>}

   </section></div>
   <footer className="statusbar glass"><span><ShieldCheck size={13}/>{health['yt-dlp']&&health['yt-dlp']!=='Unavailable'?'Engine ready':'Engine unavailable'}</span><span className="mono">{active} active</span></footer>
 </div>
}
createRoot(document.getElementById('root')!).render(<React.StrictMode><App/></React.StrictMode>);
