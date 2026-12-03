import { describe, expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { Transfer, WorkViews } from '../components/WorkViews';
import { collectionGroups, mediaDetails, transferSummary } from '../services/mediaDisplay';
import type { Job, TransferProgress } from '../services/mediaClient';
const job: Job = { id:'one', title:'Song', state:'completed', path:'/saved/song.mp3', error:null, created_at:'2026-12-03 00:00:00', attempt:1, channel:'BIEN MUSIC', channel_id:'channel-one', playlist_name:'Album', playlist_url:'https://example.com/playlist', transfer:null, details:{size_bytes:2000000,format:'MP3',media_type:'audio',height:null,fps:null,bitrate_kbps:128} };
const transfer: TransferProgress = { done:5000000,total:10000000,speed:2000000,estimated:true,phase:'Video',updated_at:1000 };
describe('media details and transfer display',()=>{
 it('shows estimates, bytes, speed and percentage without inventing unknown totals',()=>{
  expect(transferSummary(transfer,2000)).toMatchObject({percent:50,size:'5.0 MB / ≈10.0 MB',speed:'2.0 MB/s'});
  expect(transferSummary({...transfer,total:null},2000).percent).toBeNull();
  expect(transferSummary(transfer,7000).speed).toBe('Waiting…');
 });
 it('shows audio bitrate and video frame rate under the correct media',()=>{
  expect(mediaDetails(job)).toBe('2.0 MB · MP3 · ≈128 kbps');
  expect(mediaDetails({...job,details:{...job.details!,media_type:'video',format:'MKV',height:1080,fps:29.97}})).toContain('1080p · 29.97 fps');
  expect(mediaDetails({...job,details:{...job.details!,media_type:'video',fps:30}})).not.toContain('kbps');
 });
 it('groups by source identity and retains playlist membership',()=>{
  expect(collectionGroups([job,{...job,id:'two',title:'Another'}],'Channels')[0].jobs).toHaveLength(2);
  expect(collectionGroups([job,{...job,id:'three',playlist_url:null}],'Playlists')[0].jobs).toHaveLength(1);
 });
 it('never shows completed transfer bars or speed',()=>{
  const html=renderToStaticMarkup(<Transfer job={job} progress={transfer}/>);
  expect(html).toContain('Completed');expect(html).not.toContain('progressbar');expect(html).not.toContain('MB/s');
 });
 it('renders all requested library categories and file metadata',()=>{
  const noop=vi.fn();
  const html=renderToStaticMarkup(<WorkViews page="Media Library" jobs={[job]} onNew={noop} actions={{onCancel:noop,onRetry:noop,onRemove:noop,onOpen:noop,onReveal:noop,progress:{}}}/>);
  for(const label of ['All','Video','Audio','Playlists','Channels','BIEN MUSIC','128 kbps']) expect(html).toContain(label);
 });
});
