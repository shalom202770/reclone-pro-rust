import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Check, Crop, MoveUpRight, Pencil, Redo2, RotateCw, Scaling, Square, Type, Undo2, X } from 'lucide-react';
import type { RcloneItem } from '../../types';
import { useTranslation } from '../../i18n/context';
import { backend } from '../lib/backend';
import { cropTo, drawMarks, drawPicture, Edit, exportPicture, Mark, newEdit, outSize, Pt, Rect, rotate, toPicture, toView, viewSize } from '../lib/imageEdit';
import { canReplacePicture, openPicture, toBase64 } from '../lib/pictures';
import { ConfirmDialog } from './Dialogs';

type Tool = 'crop' | 'pen' | 'arrow' | 'box' | 'text';
const COLORS = ['#ef4444', '#f59e0b', '#22c55e', '#3b82f6', '#ffffff', '#111111'];
/** thin, medium, thick: part of the picture's long side, so a line looks the same on a small and on a large picture */
const WIDTHS = [0.0015, 0.003, 0.0065];
const TEXTS = [0.02, 0.032, 0.055];
const CORNER = 16; // how close (px on screen) the mouse must be to a corner of the crop frame
const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

/**
 * A plain picture editor: crop, rotate, pen, arrow, frame, text and a smaller size. The file is only touched when saving,
 * which asks each time: a copy next to the original, or replacing the original (after one more confirmation).
 */
export const ImageEditor = ({ remote, item, onClose, onSaved, onToast }: {
  remote: string; item: RcloneItem; onClose: () => void; onSaved: (path: string) => void; onToast: (msg: string, kind?: 'ok' | 'error') => void;
}) => {
  const { t } = useTranslation();
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  const [err, setErr] = useState('');
  const [hist, setHist] = useState<{ list: Edit[]; at: number }>({ list: [], at: 0 });
  const [tool, setTool] = useState<Tool | null>(null);
  const [color, setColor] = useState(COLORS[0]);
  const [thick, setThick] = useState(1);
  const [frame, setFrame] = useState<Rect | null>(null); // crop frame, in pixels of the visible picture
  const [draft, setDraft] = useState<Mark | null>(null); // the line being drawn now
  const [typing, setTyping] = useState<{ at: Pt; text: string } | null>(null);
  const [sizeOpen, setSizeOpen] = useState(false);
  const [ask, setAsk] = useState<'save' | 'replace' | 'leave' | null>(null);
  const [saving, setSaving] = useState(false);
  const [room, setRoom] = useState({ w: 0, h: 0 });
  const stage = useRef<HTMLDivElement>(null);
  const under = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);

  const edit = hist.list[hist.at] as Edit | undefined;
  const dirty = hist.at > 0;
  const commit = useCallback((e: Edit) => setHist((h) => { const list = [...h.list.slice(0, h.at + 1), e]; return { list, at: list.length - 1 }; }), []);
  const undo = useCallback(() => setHist((h) => ({ ...h, at: Math.max(0, h.at - 1) })), []);
  const redo = useCallback(() => setHist((h) => ({ ...h, at: Math.min(h.list.length - 1, h.at + 1) })), []);

  useEffect(() => {
    let gone = false; let free = () => {};
    openPicture(remote, item)
      .then((p) => {
        if (gone) { p.free(); return; }
        free = p.free; setImg(p.img); setHist({ list: [newEdit(p.img.naturalWidth, p.img.naturalHeight)], at: 0 });
      })
      .catch((e) => { if (!gone) setErr(String(e?.message || e)); });
    return () => { gone = true; free(); };
  }, [remote, item]);

  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setRoom({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const view = edit ? viewSize(edit) : { w: 1, h: 1 };
  const k = Math.max(0.001, Math.min((room.w - 48) / view.w, (room.h - 48) / view.h, 3)); // screen pixels for one picture pixel
  const long = edit ? Math.max(edit.crop.w, edit.crop.h) : 1;
  const crop = edit?.crop; const rot = edit?.rot;

  // the picture itself is drawn only when its shape on screen changes; lines are drawn on a second layer above it
  const paint = (el: HTMLCanvasElement | null, draw: (c: CanvasRenderingContext2D, scale: number) => void) => {
    const c = el?.getContext('2d');
    if (!el || !c || !edit || room.w === 0) return;
    const dpr = window.devicePixelRatio || 1;
    el.width = Math.max(1, Math.round(view.w * k * dpr)); el.height = Math.max(1, Math.round(view.h * k * dpr));
    draw(c, k * dpr);
  };
  useLayoutEffect(() => { if (img && edit) paint(under.current, (c, s) => drawPicture(c, img, edit, s)); }, [img, crop, rot, k, room]); // eslint-disable-line react-hooks/exhaustive-deps
  useLayoutEffect(() => { if (img && edit) paint(over.current, (c, s) => drawMarks(c, draft ? [...edit.marks, draft] : edit.marks, edit, s)); }, [img, edit, draft, k, room]); // eslint-disable-line react-hooks/exhaustive-deps

  const pick = (next: Tool) => {
    finishText();
    const on = tool === next ? null : next;
    setTool(on); setSizeOpen(false);
    setFrame(on === 'crop' ? { x: 0, y: 0, w: view.w, h: view.h } : null);
  };
  const applyCrop = () => {
    if (!edit || !frame) return;
    if (frame.w < view.w - 0.5 || frame.h < view.h - 0.5) commit(cropTo(edit, frame));
    setFrame(null); setTool(null);
  };
  const finishText = () => {
    if (typing && edit && typing.text.trim()) commit({ ...edit, marks: [...edit.marks, { t: 'text', at: typing.at, text: typing.text.trim(), color, size: Math.max(10, long * TEXTS[thick]), rot: edit.rot }] });
    setTyping(null);
  };

  const onDown = (e: React.PointerEvent) => {
    if (!edit || !tool || e.button !== 0 || saving) return;
    e.preventDefault();
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const at = (ev: { clientX: number; clientY: number }): Pt => [clamp((ev.clientX - box.left) / k, 0, view.w), clamp((ev.clientY - box.top) / k, 0, view.h)];
    // only the pointer that started the drag: another finger, or the mouse next to a pen, must not pull it away
    const id = e.pointerId;
    const follow = (move: (p: Pt) => void, end: () => void) => {
      const mv = (ev: PointerEvent) => { if (ev.pointerId === id) move(at(ev)); };
      const up = (ev: PointerEvent) => {
        if (ev.pointerId !== id) return; window.removeEventListener('pointermove', mv); window.removeEventListener('pointerup', up); window.removeEventListener('pointercancel', up); end(); };
      window.addEventListener('pointermove', mv); window.addEventListener('pointerup', up); window.addEventListener('pointercancel', up);
    };
    const p = at(e);

    if (tool === 'text') {
      if (typing) { finishText(); return; }
      setTyping({ at: toPicture(edit, p), text: '' });
      return;
    }
    if (tool === 'crop' && frame) {
      const f = frame; const near = CORNER / k;
      const corners: Pt[] = [[f.x, f.y], [f.x + f.w, f.y], [f.x + f.w, f.y + f.h], [f.x, f.y + f.h]];
      const hit = corners.findIndex((c) => Math.abs(c[0] - p[0]) < near && Math.abs(c[1] - p[1]) < near);
      const whole = f.w > view.w - 1 && f.h > view.h - 1;
      const inside = p[0] > f.x && p[0] < f.x + f.w && p[1] > f.y && p[1] < f.y + f.h;
      if (hit < 0 && inside && !whole) { // move the frame
        follow((q) => setFrame({ ...f, x: clamp(f.x + q[0] - p[0], 0, view.w - f.w), y: clamp(f.y + q[1] - p[1], 0, view.h - f.h) }), () => {});
        return;
      }
      const fixed = hit >= 0 ? corners[(hit + 2) % 4] : p; // pull a corner, or draw a new frame
      const min = Math.min(12 / k, view.w, view.h);
      follow((q) => {
        const w = Math.abs(q[0] - fixed[0]); const h = Math.abs(q[1] - fixed[1]);
        if (w >= min && h >= min) setFrame({ x: Math.min(q[0], fixed[0]), y: Math.min(q[1], fixed[1]), w, h });
      }, () => {});
      return;
    }
    if (tool === 'crop') return;
    const w = Math.max(2, long * WIDTHS[thick]); const from = toPicture(edit, p);
    let mark: Mark = tool === 'pen' ? { t: 'pen', pts: [from], color, w } : { t: tool, a: from, b: from, color, w };
    let moved = false;
    setDraft(mark);
    follow((q) => {
      const to = toPicture(edit, q); moved = true;
      mark = mark.t === 'pen' ? { ...mark, pts: [...mark.pts, to] } : { ...mark, b: to } as Mark;
      setDraft(mark);
    }, () => { setDraft(null); if (moved || mark.t === 'pen') commit({ ...edit, marks: [...edit.marks, mark] }); });
  };

  const leave = useCallback(() => { if (saving) return; if (dirty || typing?.text.trim()) setAsk('leave'); else onClose(); }, [dirty, typing, saving, onClose]);

  // keys belong to the editor while it is open: nothing may reach the file list behind it (Delete, Space, select all)
  const keys = useRef((_e: KeyboardEvent) => {});
  keys.current = (e) => {
    if (ask === 'leave' || ask === 'replace') return; // the confirm dialog listens for itself
    const inField = (e.target as HTMLElement)?.tagName === 'INPUT';
    const cmd = e.metaKey || e.ctrlKey;
    const key = e.key.toLowerCase();
    const mine = () => { e.preventDefault(); e.stopPropagation(); };
    if (e.key === 'Escape') {
      mine();
      if (ask) setAsk(null); else if (typing) setTyping(null); else if (sizeOpen) setSizeOpen(false); else if (frame) { setFrame(null); setTool(null); } else leave();
    } else if (e.key === 'Enter' && typing) { mine(); finishText(); } else if (e.key === 'Enter' && frame && !ask) { mine(); applyCrop(); } else if (inField) {
      if (cmd && ['f', 't', 'w', ','].includes(key)) mine();
    } else if (cmd && (key === 'z' || key === 'y')) { mine(); if (!frame && !ask) { if (key === 'y' || e.shiftKey) redo(); else undo(); } } else if (!['Tab', 'Enter', ' '].includes(e.key) || (e.target as HTMLElement)?.tagName !== 'BUTTON') mine();
  };
  useEffect(() => {
    const h = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener('keydown', h, true);
    return () => window.removeEventListener('keydown', h, true);
  }, []);

  const canReplace = canReplacePicture(item);
  const save = async (replace: boolean) => {
    if (!img || !edit) return;
    setAsk(null); setSaving(true);
    try {
      const dot = item.Path.lastIndexOf('.'); const ext = item.Path.slice(dot);
      const jpeg = !/^\.png$/i.test(ext);
      const base64 = await toBase64(await exportPicture(img, edit, jpeg ? 'image/jpeg' : 'image/png'));
      const path = replace ? item.Path : `${item.Path.slice(0, dot)} (${t('imageEdit.copySuffix')})${canReplace ? ext : '.jpg'}`;
      const res = await backend.saveFileBytes(path, base64, replace, remote, item.ID);
      if (!res.success || !res.outputPath) throw new Error(res.error || t('imageEdit.saveFailed'));
      onSaved(res.outputPath);
    } catch (e) {
      const m = String((e as Error)?.message || e);
      onToast(`${t('imageEdit.saveFailed')}: ${m === 'canvas' ? t('imageEdit.tooLarge') : m.slice(0, 160)}`, 'error');
      setSaving(false);
    }
  };

  const out = edit ? outSize(edit) : null;
  const typingAt = useMemo(() => (typing && edit ? toView(edit, typing.at) : null), [typing, edit]);
  const tb = 'flex items-center gap-1.5 rounded-md px-2.5 py-1.5 text-[12.5px] transition-colors disabled:opacity-40';
  const tone = (on: boolean) => (on ? 'bg-sky-500/20 text-sky-200' : 'text-zinc-300 enabled:hover:bg-white/[0.08]');
  const toolBtn = (id: Tool, label: string, icon: React.ReactNode) => (
    <button key={id} disabled={!edit || saving} onClick={() => pick(id)} aria-pressed={tool === id} className={`${tb} ${tone(tool === id)}`}>{icon}{label}</button>
  );
  const stop = (e: React.SyntheticEvent) => e.stopPropagation();

  return createPortal(
    // React events bubble through a portal into the file list that opened it: stop them here
    <div className="rc-dark-scope fixed inset-0 z-[105] flex items-center justify-center" onMouseDown={stop} onClick={stop} onDoubleClick={stop} onContextMenu={(e) => { e.preventDefault(); stop(e); }} onKeyDown={stop} onDragOver={stop} onDrop={stop} onWheel={stop}>
      <div role="dialog" aria-modal="true" aria-label={t('imageEdit.title')} className="flex h-[92vh] w-[min(1500px,95vw)] flex-col overflow-hidden rounded-xl border border-white/[0.1] bg-modal text-zinc-200 shadow-[0_24px_70px_rgba(0,0,0,0.55)]">
        <div className="relative flex h-11 shrink-0 items-center gap-2 px-3.5">
          <button onClick={leave} aria-label={t('imageEdit.close')} title={t('imageEdit.close')} className="flex h-[22px] w-[22px] items-center justify-center rounded-full bg-white/[0.12] text-zinc-300 hover:bg-white/[0.2] hover:text-zinc-100"><X size={12} strokeWidth={2} /></button>
          <div className="pointer-events-none absolute inset-x-40 flex items-center justify-center gap-2 text-[13px] font-medium text-zinc-300">
            <span dir="auto" className="truncate">{item.Name}</span>
            {out && <span dir="ltr" data-testid="edit-size" className="tabular shrink-0 text-[12px] font-normal text-zinc-500">{out.w} × {out.h}</span>}
          </div>
          <div className="flex-1" />
          <button onClick={undo} disabled={!dirty || !!frame || saving} aria-label={t('imageEdit.undo')} title={t('imageEdit.undo')} className="rounded-md p-1.5 text-zinc-300 enabled:hover:bg-white/[0.08] disabled:opacity-35"><Undo2 size={16} strokeWidth={1.6} className="rtl:-scale-x-100" /></button>
          <button onClick={redo} disabled={hist.at >= hist.list.length - 1 || !!frame || saving} aria-label={t('imageEdit.redo')} title={t('imageEdit.redo')} className="rounded-md p-1.5 text-zinc-300 enabled:hover:bg-white/[0.08] disabled:opacity-35"><Redo2 size={16} strokeWidth={1.6} className="rtl:-scale-x-100" /></button>
          <button onClick={() => { finishText(); setSizeOpen(false); setAsk('save'); }} disabled={(!dirty && !typing?.text.trim()) || !!frame || saving} className="rounded-md bg-sky-500/90 px-3.5 py-1 text-[13px] text-onaccent enabled:hover:bg-sky-500 disabled:opacity-40">{saving ? t('imageEdit.saving') : t('imageEdit.save')}</button>
        </div>

        <div className="relative flex h-11 shrink-0 items-center gap-1 border-y border-white/[0.07] px-3">
          {toolBtn('crop', t('imageEdit.crop'), <Crop size={15} strokeWidth={1.6} />)}
          <button disabled={!edit || !!frame || saving} onClick={() => { finishText(); if (edit) commit(rotate(edit)); }} className={`${tb} ${tone(false)}`}><RotateCw size={15} strokeWidth={1.6} />{t('imageEdit.rotate')}</button>
          <div className="relative">
            <button disabled={!edit || !!frame || saving} onClick={() => { finishText(); setSizeOpen((v) => !v); }} aria-expanded={sizeOpen} className={`${tb} ${tone(sizeOpen)}`}><Scaling size={15} strokeWidth={1.6} />{t('imageEdit.resize')}</button>
            {sizeOpen && edit && <SizeBox edit={edit} onApply={(scale) => { setSizeOpen(false); if (scale !== edit.scale) commit({ ...edit, scale }); }} />}
          </div>
          <span className="mx-1.5 h-5 w-px bg-white/[0.1]" />
          {toolBtn('pen', t('imageEdit.pen'), <Pencil size={15} strokeWidth={1.6} />)}
          {toolBtn('arrow', t('imageEdit.arrow'), <MoveUpRight size={15} strokeWidth={1.6} />)}
          {toolBtn('box', t('imageEdit.box'), <Square size={15} strokeWidth={1.6} />)}
          {toolBtn('text', t('imageEdit.text'), <Type size={15} strokeWidth={1.6} />)}
          {tool && tool !== 'crop' && (
            <>
              <span className="mx-1.5 h-5 w-px bg-white/[0.1]" />
              {COLORS.map((c, i) => (
                <button key={c} onMouseDown={(e) => e.preventDefault()} onClick={() => setColor(c)} aria-label={`${t('imageEdit.color')} ${i + 1}`} aria-pressed={color === c} className={`flex h-6 w-6 items-center justify-center rounded-full border ${color === c ? 'border-neutral-50/80' : 'border-transparent'}`}>
                  <span className="h-4 w-4 rounded-full border border-neutral-50/25" style={{ background: c }} />
                </button>
              ))}
              <span className="mx-1" />
              {[4, 7, 11].map((d, i) => (
                <button key={d} onMouseDown={(e) => e.preventDefault()} onClick={() => setThick(i)} aria-label={t(['imageEdit.thin', 'imageEdit.medium', 'imageEdit.thick'][i])} title={t(['imageEdit.thin', 'imageEdit.medium', 'imageEdit.thick'][i])} aria-pressed={thick === i} className={`flex h-7 w-7 items-center justify-center rounded-md ${thick === i ? 'bg-white/[0.14]' : 'hover:bg-white/[0.07]'}`}>
                  <span className="rounded-full bg-zinc-200" style={{ width: d, height: d }} />
                </button>
              ))}
            </>
          )}
          {frame && (
            <>
              <div className="flex-1" />
              <span dir="ltr" className="tabular text-[12px] text-zinc-400">{Math.round(frame.w)} × {Math.round(frame.h)}</span>
              <button onClick={applyCrop} className="ms-2 flex items-center gap-1.5 rounded-md bg-sky-500/90 px-3 py-1 text-[12.5px] text-onaccent hover:bg-sky-500"><Check size={14} />{t('imageEdit.applyCrop')}</button>
              <button onClick={() => { setFrame(null); setTool(null); }} className="rounded-md px-3 py-1 text-[12.5px] text-zinc-300 hover:bg-white/[0.07]">{t('browser.cancel')}</button>
            </>
          )}
        </div>

        <div ref={stage} dir="ltr" className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-main">
          {err && <div dir="auto" className="max-w-md px-6 text-center text-[13px] text-zinc-400">{t('imageEdit.openFailed')}: {err}</div>}
          {!err && !img && <span className="h-7 w-7 animate-spin rounded-full border-2 border-white/15 border-t-white/70" />}
          {img && edit && (
            <div
              data-testid="edit-stage" onPointerDown={onDown}
              className={`relative touch-none select-none ${tool === 'text' ? 'cursor-text' : tool ? 'cursor-crosshair' : ''}`}
              style={{ width: view.w * k, height: view.h * k }}
            >
              <canvas ref={under} className="absolute inset-0 h-full w-full" />
              <canvas ref={over} className="absolute inset-0 h-full w-full" />
              {frame && <CropFrame frame={frame} k={k} />}
              {typing && typingAt && (
                <input
                  autoFocus dir="auto" value={typing.text} aria-label={t('imageEdit.text')} placeholder={t('imageEdit.typeHere')}
                  onChange={(e) => setTyping({ ...typing, text: e.target.value })} onPointerDown={stop}
                  className="absolute -translate-x-1/2 -translate-y-1/2 rounded border border-dashed border-neutral-50/60 bg-neutral-900/30 px-1 text-center font-semibold outline-none placeholder:text-neutral-50/50"
                  style={{ left: typingAt[0] * k, top: typingAt[1] * k, color, fontSize: Math.max(12, long * TEXTS[thick] * k), width: `${Math.max(9, typing.text.length + 3)}ch`, maxWidth: view.w * k }}
                />
              )}
            </div>
          )}
          {ask === 'save' && (
            <div dir="auto" className="absolute inset-0 z-10 flex items-center justify-center bg-neutral-950/45" onMouseDown={() => setAsk(null)}>
              <div role="dialog" aria-label={t('imageEdit.saveTitle')} dir={document.documentElement.dir || 'ltr'} onMouseDown={stop} className="w-[400px] rounded-xl border border-white/[0.12] bg-modal p-5 shadow-2xl">
                <div className="mb-2 text-sm font-medium">{t('imageEdit.saveTitle')}</div>
                <div className="text-[13px] leading-relaxed text-zinc-400">{t(canReplace ? 'imageEdit.saveHint' : 'imageEdit.saveHintJpeg')}</div>
                <div className="mt-4 flex flex-wrap gap-2">
                  <button autoFocus onClick={() => save(false)} className="rounded-md bg-sky-500/90 px-3.5 py-1.5 text-[13px] text-onaccent hover:bg-sky-500">{t('imageEdit.saveCopy')}</button>
                  {canReplace && <button onClick={() => setAsk('replace')} className="rounded-md border border-white/[0.14] px-3.5 py-1.5 text-[13px] text-zinc-200 hover:bg-white/[0.07]">{t('imageEdit.replace')}</button>}
                  <button onClick={() => setAsk(null)} className="rounded-md px-3 py-1.5 text-[13px] text-zinc-300 hover:bg-white/[0.07]">{t('browser.cancel')}</button>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
      {ask === 'replace' && <ConfirmDialog danger title={t('imageEdit.replaceTitle')} message={t('imageEdit.replaceText', { name: item.Name })} confirmLabel={t('imageEdit.replace')} cancelLabel={t('browser.cancel')} onConfirm={() => save(true)} onClose={() => setAsk(null)} />}
      {ask === 'leave' && <ConfirmDialog danger title={t('imageEdit.leaveTitle')} message={t('imageEdit.leaveText')} confirmLabel={t('imageEdit.leave')} cancelLabel={t('imageEdit.stay')} onConfirm={onClose} onClose={() => setAsk(null)} />}
    </div>,
    document.body,
  );
};

/** The crop frame: what is outside it is darker; a corner can be pulled, the frame can be moved. */
const CropFrame = ({ frame: f, k }: { frame: Rect; k: number }) => (
  <div className="pointer-events-none absolute inset-0 overflow-hidden">
    <div data-testid="crop-frame" className="absolute border border-neutral-50" style={{ left: f.x * k, top: f.y * k, width: f.w * k, height: f.h * k, boxShadow: '0 0 0 9999px rgb(0 0 0 / 0.55)' }}>
      {['-left-px -top-px border-l-[3px] border-t-[3px]', '-right-px -top-px border-r-[3px] border-t-[3px]', '-bottom-px -left-px border-b-[3px] border-l-[3px]', '-bottom-px -right-px border-b-[3px] border-r-[3px]'].map((c) => (
        <span key={c} className={`absolute h-4 w-4 border-neutral-50 ${c}`} />
      ))}
    </div>
  </div>
);

/** Make the picture smaller: by percent, or by its width in pixels (the height follows). */
const SizeBox = ({ edit, onApply }: { edit: Edit; onApply: (scale: number) => void }) => {
  const { t } = useTranslation();
  const v = viewSize(edit);
  const [width, setWidth] = useState(String(outSize(edit).w));
  const w = Math.round(Number(width)); const ok = w >= 1 && w <= v.w;
  const apply = () => { if (ok) onApply(w === Math.round(v.w) ? 1 : w / v.w); };
  return (
    <div className="absolute start-0 top-full z-20 mt-1.5 w-[250px] rounded-lg border border-white/[0.12] bg-pop p-3 text-[12.5px] shadow-xl">
      <div className="mb-2.5 flex gap-1">
        {[100, 75, 50, 25].map((p) => (
          <button key={p} onClick={() => onApply(p / 100)} className={`tabular flex-1 rounded-md py-1 ${Math.round(edit.scale * 100) === p ? 'bg-white/[0.14] text-zinc-100' : 'bg-white/[0.05] text-zinc-300 hover:bg-white/[0.1]'}`}>{p}%</button>
        ))}
      </div>
      <div className="flex items-center gap-2">
        <span className="text-zinc-400">{t('imageEdit.width')}</span>
        <input dir="ltr" value={width} inputMode="numeric" aria-label={t('imageEdit.width')} onChange={(e) => setWidth(e.target.value.replace(/\D/g, ''))} onKeyDown={(e) => { if (e.key === 'Enter') apply(); }} className="tabular w-16 rounded border border-white/[0.12] bg-transparent px-1.5 py-0.5 text-center outline-none focus:border-sky-400/60" />
        <span dir="ltr" className="tabular text-zinc-500">× {ok ? Math.max(1, Math.round((v.h * w) / v.w)) : '--'}</span>
        <div className="flex-1" />
        <button onClick={apply} disabled={!ok} className="rounded-md bg-sky-500/90 px-2.5 py-1 text-onaccent disabled:opacity-40">{t('imageEdit.apply')}</button>
      </div>
      {!ok && <div className="mt-2 text-[11.5px] text-zinc-500">{t('imageEdit.onlySmaller', { max: Math.round(v.w) })}</div>}
    </div>
  );
};
export default ImageEditor;
