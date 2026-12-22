import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { ChevronLeft, ChevronRight, ExternalLink, Maximize2, Minimize2, Pencil, X } from 'lucide-react';
import type { RcloneItem } from '../../types';
import { useTranslation } from '../../i18n/context';
import { FileIcon } from './FileIcon';
import { MediaPlayer } from './MediaPlayer';
import { PdfView } from './PdfView';
import { formatBytes, getFileCategory } from '../../lib/utils';
import { ZoomImage } from './ZoomImage';
import { backend } from '../lib/backend';
import { canEditPicture } from '../lib/pictures';
import { knownThumb, loadThumb, versioned } from '../lib/thumbs';
import type { Backend } from '../../types/backend';

type Preview = Awaited<ReturnType<Backend['getPreview']>>;

const reduceMotion = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

const fmtDate = (v: unknown) => { if (!v) return null; const d = new Date(v as string); return isNaN(d.getTime()) ? null : d.toLocaleString('he-IL', { dateStyle: 'long', timeStyle: 'short' }); };

/** Like Finder's Space on a folder or an archive: a big icon with size, contents and dates. */
const InfoCard = ({ remote, item }: { remote: string; item: RcloneItem }) => {
  const { t } = useTranslation();
  const [meta, setMeta] = useState<any>(null);
  useEffect(() => {
    let alive = true; setMeta(null);
    backend.getFileMetadata(item.Path, remote).then((r) => { if (alive && r.success && r.metadata) setMeta(r.metadata); }).catch(() => {});
    return () => { alive = false; };
  }, [remote, item.Path]);
  const ext = item.Name.includes('.') ? item.Name.split('.').pop()!.toUpperCase() : '';
  const kind = item.IsDir ? t('browser.folder') : ext ? `${t('browser.file')} ${ext}` : t('browser.file');
  const size = meta ? (meta.size ?? item.Size) : item.IsDir ? null : item.Size;
  const rows: Array<[string, React.ReactNode]> = [
    [t('uiFiles.size'), size == null ? '…' : `${formatBytes(size, 2)}${size >= 1024 ? ` (${size.toLocaleString('en-US')} B)` : ''}`],
    ...(item.IsDir ? [[t('uiFiles.contents'), meta ? t('uiFiles.contentsValue', { files: meta.fileCount ?? 0, dirs: meta.dirCount ?? 0 }) : '…'] as [string, React.ReactNode]] : []),
    [t('uiFiles.created'), meta ? (fmtDate(meta.created) ?? '--') : '…'],
    [t('uiFiles.modified'), fmtDate(meta?.modified) ?? fmtDate(item.ModTime) ?? '--'],
  ];
  return (
    <div className="flex h-full w-full flex-col items-center justify-center gap-5 overflow-auto p-8">
      <FileIcon name={item.Name} isDir={item.IsDir} size={200} />
      <div className="max-w-xl text-center">
        <div dir="auto" className="break-words text-[24px] font-medium text-zinc-100">{item.Name}</div>
        <div className="mt-1.5 text-[15px] text-zinc-400">{kind}</div>
      </div>
      <div className="w-full max-w-lg">
        {rows.map(([k, v]) => (
          <div key={k} className="flex gap-4 border-t border-white/[0.09] py-2.5 text-[14.5px]">
            <span className="w-28 shrink-0 text-zinc-500">{k}</span>
            <span dir="auto" className="min-w-0 flex-1 break-words text-start text-zinc-200">{v}</span>
          </div>
        ))}
      </div>
    </div>
  );
};

/**
 * Quick look (Space), like Finder: the window grows out of the file you picked and shrinks back into it when closed.
 * While the file loads a small ring turns; then the content opens with a short zoom-in.
 * Pictures, video, sound, PDF and text. Left/Right move to the next/previous file; Space or Esc closes.
 * Cloud video, sound, PDF and pictures are streamed through the engine, so they start without a full download.
 */
export const QuickLook = ({ remote, items, index, local, origin, onIndex, onClose, onOpen, onEdit }: {
  remote: string; items: RcloneItem[]; index: number; local: boolean;
  /** where the file sits on screen, to grow from (and shrink back to) */
  origin: (item: RcloneItem) => DOMRect | null;
  onIndex: (i: number) => void; onClose: () => void; onOpen: (item: RcloneItem) => void;
  onEdit: (item: RcloneItem) => void;
}) => {
  const { t, isRtl } = useTranslation();
  const item = items[index];
  const [pv, setPv] = useState<Preview | null>(null);
  const [sharp, setSharp] = useState(false); // the real content is ready: drop the blurred stand-in
  const [failed, setFailed] = useState(false);
  /** the file's thumbnail, shown enlarged and softly blurred while the full picture / video loads (like Apple Photos) */
  const [poster, setPoster] = useState<string | null>(null);
  /** loading took longer than a moment: only then a small ring appears, so quick files just open */
  const [slow, setSlow] = useState(false);
  const panel = useRef<HTMLDivElement>(null);
  const [phase, setPhase] = useState<'from' | 'open' | 'closing'>(reduceMotion() ? 'open' : 'from');
  const [fromTf, setFromTf] = useState('');

  useEffect(() => {
    let cancelled = false;
    setPv(null); setSharp(false); setFailed(false); setSlow(false);
    const cat = getFileCategory(item.Name, item.IsDir);
    const wantsPoster = !item.IsDir && (cat === 'image' || cat === 'video');
    const known = wantsPoster ? knownThumb(remote, item) : undefined;
    setPoster(known ?? null);
    if (wantsPoster && !known) loadThumb(remote, item).then((u) => { if (!cancelled && u) setPoster(u); }).catch(() => {});
    const slowTimer = setTimeout(() => { if (!cancelled) setSlow(true); }, 300);
    if (item.IsDir) { setPv({ kind: 'none' } as Preview); return () => { cancelled = true; clearTimeout(slowTimer); }; }
    backend.getPreview(remote, item.Path, item.Size)
      .then((r) => { if (!cancelled) setPv(r.url ? { ...r, url: versioned(r.url, item) } : r); })
      .catch((e) => { if (!cancelled) setPv({ kind: 'none', error: String(e?.message || e) }); });
    return () => { cancelled = true; clearTimeout(slowTimer); };
  }, [remote, item.Path, item.Size]); // eslint-disable-line react-hooks/exhaustive-deps

  /**
   * Full screen: the panel fills the window and the window itself goes full screen (a page may not do that by itself in
   * the macOS web view). On the way out the window returns to what it was.
   */
  const [full, setFull] = useState(false);
  const fullRef = useRef(false);
  const windowWasFull = useRef(false);
  const goFull = useCallback((on: boolean) => {
    if (fullRef.current === on) return;
    fullRef.current = on; setFull(on);
    if (on) backend.setWindowFullscreen(true).then((was) => { windowWasFull.current = was; }).catch(() => {});
    else if (!windowWasFull.current) backend.setWindowFullscreen(false).catch(() => {});
  }, []);
  useEffect(() => () => goFull(false), [goFull]);

  /** transform that puts the panel exactly over the file's icon */
  const toOrigin = useCallback((it: RcloneItem) => {
    const r = origin(it); const p = panel.current?.getBoundingClientRect();
    if (!r || !p || !p.width) return 'scale(0.85)';
    const s = Math.max(0.06, Math.min(r.width / p.width, r.height / p.height));
    const dx = r.left + r.width / 2 - (p.left + p.width / 2);
    const dy = r.top + r.height / 2 - (p.top + p.height / 2);
    return `translate(${dx}px, ${dy}px) scale(${s})`;
  }, [origin]);

  useLayoutEffect(() => {
    if (phase !== 'from') return;
    setFromTf(toOrigin(item));
    const id = requestAnimationFrame(() => requestAnimationFrame(() => setPhase('open')));
    return () => cancelAnimationFrame(id);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const close = useCallback(() => {
    if (reduceMotion() || fullRef.current) { goFull(false); onClose(); return; }
    setFromTf(toOrigin(item));
    setPhase('closing');
    setTimeout(onClose, 200);
  }, [item, onClose, toOrigin, goFull]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === 'INPUT') return;
      if (e.key === 'Escape' && fullRef.current) { e.preventDefault(); e.stopPropagation(); goFull(false); return; } // back to the window first
      if (e.key === 'Escape' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); close(); return; }
      // "next" is the arrow in reading order: left in Hebrew, right in English
      const nextKey = isRtl ? 'ArrowLeft' : 'ArrowRight';
      const prevKey = isRtl ? 'ArrowRight' : 'ArrowLeft';
      if (e.key === nextKey || e.key === 'ArrowDown') { e.preventDefault(); e.stopPropagation(); if (index < items.length - 1) onIndex(index + 1); }
      if (e.key === prevKey || e.key === 'ArrowUp') { e.preventDefault(); e.stopPropagation(); if (index > 0) onIndex(index - 1); }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [index, items.length, onIndex, close, isRtl, goFull]);

  const openBtn = local && !item.IsDir && (
    <button onClick={() => onOpen(item)} className="flex items-center gap-2 rounded-md border border-white/[0.14] px-3.5 py-1.5 text-[13px] text-zinc-200 transition-colors hover:bg-white/[0.07]"><ExternalLink size={14} strokeWidth={1.5} />{t('preview.openApp')}</button>
  );
  const fallback = (msg: string) => (
    <div className="flex flex-col items-center gap-4 text-center">
      <FileIcon name={item.Name} isDir={false} size={120} />
      <div className="max-w-sm text-[13px] text-zinc-400">{msg}</div>
      {openBtn}
    </div>
  );

  /**
   * While a picture / video / PDF loads: if the file has a thumbnail, it fills the window enlarged and softly blurred
   * (like Apple Photos with an iCloud original) and a small ring turns in the corner; the real file then fades in over it.
   * Without a thumbnail: a quiet ring in the middle. Neither shows for loads shorter than 0.3 s.
   */
  const waiting = !failed && (!pv || (!sharp && (pv.kind === 'image' || pv.kind === 'video' || pv.kind === 'pdf') && !pv.error && !pv.tooBig));
  const usePoster = !!poster && !failed && (!pv || ((pv.kind === 'image' || pv.kind === 'video') && !pv.error && !pv.tooBig));
  const standIn = (
    <>
      {usePoster && (
        <div className={`pointer-events-none absolute inset-0 overflow-hidden transition-opacity duration-300 ease-out ${sharp ? 'opacity-0' : 'opacity-100'}`}>
          <img src={poster!} alt="" draggable={false} className="h-full w-full scale-[1.04] object-contain blur-[10px] brightness-[0.82]" />
        </div>
      )}
      {waiting && slow && (usePoster ? (
        <span className="pointer-events-none absolute bottom-4 end-4 z-10 h-[22px] w-[22px] animate-spin rounded-full border-2 border-white/25 border-t-white/85" />
      ) : (
        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-3">
          <span className="h-7 w-7 animate-spin rounded-full border-2 border-white/15 border-t-white/70" />
          {!local && <span className="text-[12px] text-zinc-500">{t('preview.loadingCloud')}</span>}
        </div>
      ))}
    </>
  );
  // with a thumbnail the file fades in over it; without one it opens with a short zoom-in
  const reveal = usePoster
    ? `transition-opacity duration-300 ease-out ${sharp ? 'opacity-100' : 'opacity-0'}`
    : `transition-[opacity,transform] duration-300 ease-out ${sharp ? 'scale-100 opacity-100' : 'scale-[0.94] opacity-0'}`;

  const body = () => {
    if (!pv) return null;
    if (item.IsDir) return <InfoCard remote={remote} item={item} />;
    if (pv.error) return fallback(t('preview.error', { error: pv.error }));
    if (pv.tooBig) return fallback(t('preview.tooBig'));
    if (pv.kind === 'none') return <InfoCard remote={remote} item={item} />;
    if (pv.unsupported) return fallback(t('preview.none'));
    if (failed) return fallback(t('preview.cannotPlay'));
    switch (pv.kind) {
      case 'image':
        return <div className={`relative h-full w-full ${reveal}`}><ZoomImage src={pv.url!} alt={item.Name} onLoad={() => setSharp(true)} onError={() => setFailed(true)} /></div>;
      case 'video':
        return <div className={`relative h-full w-full ${reveal}`}><MediaPlayer key={pv.url} src={pv.url!} kind="video" onReady={() => setSharp(true)} onFullscreen={() => goFull(!fullRef.current)} /></div>;
      case 'audio':
        return <MediaPlayer key={pv.url} src={pv.url!} kind="audio" cover={<FileIcon name={item.Name} isDir={false} size={120} />} />;
      case 'pdf':
        return <div className={`relative h-full w-full ${reveal}`}><PdfView url={pv.url!} onReady={() => setSharp(true)} /></div>;
      case 'text':
        return (
          <div className="h-full w-full overflow-auto px-6 py-5">
            <pre dir="auto" className="whitespace-pre-wrap break-words text-start font-mono text-[12.5px] leading-relaxed text-zinc-200">{pv.text}</pre>
            {pv.truncated && <div className="mt-3 text-[12px] text-zinc-500">{t('preview.truncated')}</div>}
          </div>
        );
      default: return fallback(t('preview.none'));
    }
  };

  const shown = phase === 'open';
  const barBtn = 'flex h-[26px] w-[26px] items-center justify-center rounded-md text-zinc-400 transition-colors hover:bg-white/[0.1] hover:text-zinc-100';
  // previous / next only show when the mouse is over the picture, so the window stays empty and calm
  const edgeBtn = 'absolute top-1/2 z-10 flex h-9 w-9 -translate-y-1/2 items-center justify-center rounded-full bg-neutral-700/80 text-neutral-100 opacity-0 backdrop-blur transition-opacity hover:bg-neutral-600/90 group-hover/ql:opacity-100 disabled:hidden';
  return createPortal(
    // like macOS Quick Look: a plain window over the files, no dimmed background
    <div className="fixed inset-0 z-[115] flex items-center justify-center" onMouseDown={close}>
      <div
        ref={panel}
        role="dialog" aria-modal="true" aria-label={t('preview.title')}
        onMouseDown={(e) => e.stopPropagation()}
        style={{ transform: shown ? 'none' : fromTf || 'scale(0.9)', transition: phase === 'from' ? 'none' : 'transform 220ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 180ms', opacity: shown ? 1 : 0 }}
        className={`rc-dark-scope flex origin-center flex-col overflow-hidden bg-modal text-zinc-200 ${full ? 'h-screen w-screen' : 'h-[90vh] w-[min(1400px,92vw)] rounded-xl border border-white/[0.1] shadow-[0_24px_70px_rgba(0,0,0,0.55)]'}`}
      >
        <div className="relative flex h-11 shrink-0 items-center px-3.5">
          <button onClick={close} aria-label={t('preview.close')} title={t('preview.close')} className="flex h-[22px] w-[22px] items-center justify-center rounded-full bg-white/[0.12] text-zinc-300 transition-colors hover:bg-white/[0.2] hover:text-zinc-100"><X size={12} strokeWidth={2} /></button>
          <div dir="auto" title={item.Name} className="pointer-events-none absolute inset-x-16 flex items-center justify-center gap-2 text-[13px] font-medium text-zinc-300">
            <FileIcon name={item.Name} isDir={item.IsDir} size={16} />
            <span className="truncate">{item.Name}</span>
          </div>
          <div className="flex-1" />
          {pv?.kind === 'image' && !failed && !pv.error && canEditPicture(item) && <button onClick={() => { goFull(false); onEdit(item); }} aria-label={t('imageEdit.menu')} title={t('imageEdit.menu')} className={barBtn}><Pencil size={14} strokeWidth={1.6} /></button>}
          {(pv?.kind === 'image' || pv?.kind === 'pdf') && !failed && !pv.error && <button onClick={() => goFull(!full)} aria-label={t(full ? 'preview.exitFullscreen' : 'preview.fullscreen')} title={t(full ? 'preview.exitFullscreen' : 'preview.fullscreen')} className={barBtn}>{full ? <Minimize2 size={14} strokeWidth={1.6} /> : <Maximize2 size={14} strokeWidth={1.6} />}</button>}
          {local && !item.IsDir && <button onClick={() => onOpen(item)} aria-label={t('preview.openApp')} title={t('preview.openApp')} className={barBtn}><ExternalLink size={14} strokeWidth={1.6} /></button>}
        </div>
        <div className="group/ql relative flex min-h-0 flex-1 items-center justify-center bg-main">
          {standIn}
          {body()}
          {items.length > 1 && (
            <>
              <button onClick={() => onIndex(index - 1)} disabled={index === 0} aria-label={t('preview.prev')} title={t('preview.prev')} className={`${edgeBtn} start-2`}><ChevronRight size={18} strokeWidth={1.8} className="ltr:-scale-x-100" /></button>
              <button onClick={() => onIndex(index + 1)} disabled={index >= items.length - 1} aria-label={t('preview.next')} title={t('preview.next')} className={`${edgeBtn} end-2`}><ChevronLeft size={18} strokeWidth={1.8} className="ltr:-scale-x-100" /></button>
            </>
          )}
        </div>
      </div>
    </div>,
    document.body,
  );
};
export default QuickLook;
