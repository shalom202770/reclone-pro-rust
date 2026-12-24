import { backend } from './backend';
import { isTauri } from './backend.tauri';
import { pendingBytes, TransferRequest } from './transferStore';

export interface SpaceProblem { remote: string; needed: number; free: number; requests: TransferRequest[] }

/** Below this, a transfer starts at once: asking the cloud for its free space would take longer than it is worth. */
const SMALL = 50 * 1024 * 1024;
/** A slow answer never holds a transfer back for longer than this. */
const PATIENCE = 8000;

/** The missing room, when it is certain that these transfers (all to one target) do not fit; otherwise null. */
export const findSpaceProblem = async (requests: TransferRequest[]): Promise<SpaceProblem | null> => {
  // moving inside one account or disk needs no new room
  const adds = requests.filter((r) => !(r.op === 'move' && r.srcRemote === r.dstRemote));
  if (!isTauri() || !adds.length) return null;
  const known = adds.every((r) => r.isDir === false && r.size !== undefined);
  const waiting = pendingBytes(adds[0].dstRemote);
  if (known && waiting + adds.reduce((n, r) => n + (r.size ?? 0), 0) < SMALL) return null;
  try {
    const res = await Promise.race([
      backend.checkSpace!(adds[0].dstRemote, adds[0].dstPath, adds.map(({ srcRemote, srcPath, size, isDir }) => ({ srcRemote, srcPath, size, isDir }))),
      new Promise<null>((r) => { setTimeout(() => r(null), PATIENCE); }),
    ]);
    if (!res || res.free === null) return null;
    const needed = res.needed + waiting;
    return needed > res.free ? { remote: adds[0].dstRemote, needed, free: res.free, requests } : null;
  } catch { return null; }
};
