import type { RcloneItem } from '../../types';
import { backend } from './backend';

// Thumbnails already fetched: grid tiles come and go while scrolling (virtualization), and Quick Look shows the same
// picture, blurred, while the full file loads.
const memory = new Map<string, string>();
const keyOf = (remote: string, item: RcloneItem) => `${remote}\u0000${item.Path}\u0000${item.ModTime}`;

/**
 * The same address for another version of a file: without it the page would go on showing the picture it remembers after
 * the file was replaced.
 */
export const versioned = (url: string, item: RcloneItem) =>
  /^(local-resource:|reclone-stream:|http:\/\/reclone-stream\.)/.test(url) ? `${url}${url.includes('?') ? '&' : '?'}v=${encodeURIComponent(item.ModTime)}` : url;

/** A thumbnail already in memory, or undefined. */
export const knownThumb = (remote: string, item: RcloneItem): string | undefined => memory.get(keyOf(remote, item));

/** The thumbnail address for a file (from memory, or asked from the engine and then remembered); null when there is none. */
export const loadThumb = async (remote: string, item: RcloneItem): Promise<string | null> => {
  const known = memory.get(keyOf(remote, item));
  if (known) return known;
  const made = await backend.getThumbnailUrl(remote, item.Path, item.ID);
  if (!made) return null;
  const url = versioned(made, item);
  if (memory.size > 800) memory.clear();
  memory.set(keyOf(remote, item), url);
  return url;
};
