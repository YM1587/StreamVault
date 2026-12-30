import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';

export function UpdateControl({ active }: { active: number }) {
  const [update, setUpdate] = useState<Update | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const desktop = '__TAURI_INTERNALS__' in window;
  const [supported, setSupported] = useState<boolean | null>(null);
  useEffect(() => {
    if (desktop) void invoke<boolean>('supports_in_app_updates').then(setSupported).catch(() => setSupported(false));
  }, [desktop]);

  async function checkForUpdates() {
    setBusy(true);
    setMessage('Checking for updates…');
    try {
      const available = await check();
      setUpdate(available);
      setMessage(available ? `Version ${available.version} is available.` : 'You have the latest version.');
    } catch (error) {
      setMessage(`Could not check for updates: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function installUpdate() {
    if (!update) return;
    setBusy(true);
    setMessage(`Downloading version ${update.version}…`);
    let downloaded = 0;
    let total = 0;
    try {
      await update.downloadAndInstall(event => {
        if (event.event === 'Started') total = event.data.contentLength ?? 0;
        if (event.event === 'Progress') downloaded += event.data.chunkLength;
        if (event.event === 'Finished') setMessage('Installing update…');
        else if (total > 0) setMessage(`Downloading update… ${Math.min(100, Math.floor(downloaded / total * 100))}%`);
      });
      setMessage('Update installed. Restarting…');
      await relaunch();
    } catch (error) {
      setMessage(`Update failed: ${String(error)}`);
      setBusy(false);
    }
  }

  return <div><button className="button" onClick={checkForUpdates} disabled={!desktop || supported !== true || busy}>Check for updates</button>{update && <button className="button primary" onClick={installUpdate} disabled={busy || active > 0}>Install version {update.version}</button>}{update && !busy && active > 0 && <p>Installing restarts StreamVault. Wait for your downloads to finish, or cancel them first.</p>}{desktop && supported === false && <p>In-app updates on Linux require the AppImage. DEB installations use the installers on GitHub Releases.</p>}{message && <p role="status">{message}</p>}</div>;
}
