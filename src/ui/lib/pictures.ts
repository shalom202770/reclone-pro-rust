import type { RcloneItem } from '../../types';
import { backend } from './backend';
import { versioned } from './thumbs';

const extOf = (name: string) => name.split('.').pop()?.toLowerCase() ?? '';
/** Pictures the editor opens (a still picture made of pixels). */
export const canEditPicture = (item: RcloneItem) => !item.IsDir && ['png', 'jpg', 'jpeg', 'webp', 'bmp', 'heic', 'heif'].includes(extOf(item.Name));
/** Kinds that can be written back under the same name. */
export const canReplacePicture = (item: RcloneItem) => ['png', 'jpg', 'jpeg'].includes(extOf(item.Name));
export const canBePdfPage = (item: RcloneItem) => canEditPicture(item) || (!item.IsDir && extOf(item.Name) === 'gif');

/** Read a picture (on this computer or in the cloud) for drawing on a canvas. Call `free` when done with it. */
export const openPicture = async (remote: string, item: RcloneItem): Promise<{ img: HTMLImageElement; free: () => void }> => {
  const pv = await backend.getPreview(remote, item.Path, item.Size);
  if (!pv.url || pv.kind !== 'image') throw new Error(pv.error || item.Name);
  const res = await fetch(versioned(pv.url, item));
  if (!res.ok) throw new Error(`${item.Name} (${res.status})`);
  const src = URL.createObjectURL(await res.blob());
  const free = () => URL.revokeObjectURL(src);
  const img = new Image(); img.src = src;
  try { await img.decode(); } catch { free(); throw new Error(item.Name); }
  return { img, free };
};

export const toBase64 = (blob: Blob): Promise<string> => new Promise((resolve, reject) => {
  const r = new FileReader();
  r.onload = () => resolve(String(r.result).split(',')[1] ?? '');
  r.onerror = () => reject(r.error ?? new Error('read'));
  r.readAsDataURL(blob);
});
