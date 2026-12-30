export type LinkKind = 'video' | 'playlist' | 'choose';

// Sites add a playlist to the address of a video opened from one, so a link that
// names both is not a request for the whole playlist: ask instead of guessing.
export function linkKind(source: string): LinkKind {
  let link: URL;
  try { link = new URL(source); } catch { return 'video'; } // The backend explains invalid links.
  if (/\/playlists?(\/|$)/.test(link.pathname)) return 'playlist';
  return link.searchParams.get('list') ? 'choose' : 'video';
}
