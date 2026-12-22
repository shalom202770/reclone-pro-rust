/**
 * Picture editing without touching the pixels until saving: the picture stays as it was opened and the edit is a small
 * description (crop, rotation, drawings, final size) that is drawn again each time. All coordinates are pixels of the
 * opened picture, so drawings stay in place when the picture is cropped or rotated afterwards.
 */
export type Pt = [number, number];
export type Rot = 0 | 90 | 180 | 270;
export interface Rect { x: number; y: number; w: number; h: number }
export type Mark =
  | { t: 'pen'; pts: Pt[]; color: string; w: number }
  | { t: 'arrow' | 'box'; a: Pt; b: Pt; color: string; w: number }
  /** `rot`: how the picture was turned when the text was written, so the text reads upright from there */
  | { t: 'text'; at: Pt; text: string; color: string; size: number; rot: Rot };
export interface Edit { crop: Rect; rot: Rot; scale: number; marks: Mark[] }

export const newEdit = (w: number, h: number): Edit => ({ crop: { x: 0, y: 0, w, h }, rot: 0, scale: 1, marks: [] });

/** Size of the visible picture (cropped and rotated), before the final resize. */
export const viewSize = (e: Edit) => (e.rot % 180 ? { w: e.crop.h, h: e.crop.w } : { w: e.crop.w, h: e.crop.h });
/** Size of the file that will be saved. */
export const outSize = (e: Edit) => { const v = viewSize(e); return { w: Math.max(1, Math.round(v.w * e.scale)), h: Math.max(1, Math.round(v.h * e.scale)) }; };

/** Canvas transform (a, b, c, d, e, f) from picture pixels to the visible picture, enlarged k times. */
export const matrix = ({ crop: c, rot }: Edit, k = 1): [number, number, number, number, number, number] => {
  switch (rot) {
    case 90: return [0, k, -k, 0, k * (c.h + c.y), -k * c.x];
    case 180: return [-k, 0, 0, -k, k * (c.w + c.x), k * (c.h + c.y)];
    case 270: return [0, -k, k, 0, -k * c.y, k * (c.w + c.x)];
    default: return [k, 0, 0, k, -k * c.x, -k * c.y];
  }
};
export const toView = (e: Edit, [x, y]: Pt): Pt => { const [a, b, c, d, tx, ty] = matrix(e); return [a * x + c * y + tx, b * x + d * y + ty]; };
export const toPicture = (e: Edit, [vx, vy]: Pt): Pt => {
  const [a, b, c, d, tx, ty] = matrix(e); const det = a * d - b * c;
  return [(d * (vx - tx) - c * (vy - ty)) / det, (a * (vy - ty) - b * (vx - tx)) / det];
};

/** Crop to a frame drawn on the visible picture. */
export const cropTo = (e: Edit, frame: Rect): Edit => {
  const v = viewSize(e);
  const cx = (n: number) => Math.min(v.w, Math.max(0, n)); const cy = (n: number) => Math.min(v.h, Math.max(0, n));
  const p = toPicture(e, [cx(frame.x), cy(frame.y)]); const q = toPicture(e, [cx(frame.x + frame.w), cy(frame.y + frame.h)]);
  const x = Math.round(Math.min(p[0], q[0])); const y = Math.round(Math.min(p[1], q[1]));
  const w = Math.max(1, Math.round(Math.abs(p[0] - q[0]))); const h = Math.max(1, Math.round(Math.abs(p[1] - q[1])));
  return { ...e, crop: { x, y, w, h } };
};
export const rotate = (e: Edit): Edit => ({ ...e, rot: ((e.rot + 90) % 360) as Rot });

const drawMark = (ctx: CanvasRenderingContext2D, m: Mark) => {
  ctx.strokeStyle = m.color; ctx.fillStyle = m.color; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
  if (m.t === 'text') {
    ctx.save();
    ctx.translate(m.at[0], m.at[1]); ctx.rotate((-m.rot * Math.PI) / 180);
    ctx.font = `600 ${m.size}px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif`;
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.direction = /[\u0590-\u08ff]/.test(m.text) ? 'rtl' : 'ltr';
    ctx.fillText(m.text, 0, 0);
    ctx.restore();
    return;
  }
  ctx.lineWidth = m.w;
  ctx.beginPath();
  if (m.t === 'pen') {
    const [p0, ...rest] = m.pts;
    ctx.moveTo(p0[0], p0[1]);
    if (!rest.length) ctx.lineTo(p0[0], p0[1]); // a dot
    // smooth: curve through the middle of each pair of points
    for (let i = 0; i < rest.length; i++) {
      const c = rest[i]; const n = rest[i + 1];
      if (n) ctx.quadraticCurveTo(c[0], c[1], (c[0] + n[0]) / 2, (c[1] + n[1]) / 2); else ctx.lineTo(c[0], c[1]);
    }
    ctx.stroke();
  } else if (m.t === 'box') {
    ctx.strokeRect(Math.min(m.a[0], m.b[0]), Math.min(m.a[1], m.b[1]), Math.abs(m.a[0] - m.b[0]), Math.abs(m.a[1] - m.b[1]));
  } else {
    const ang = Math.atan2(m.b[1] - m.a[1], m.b[0] - m.a[0]);
    const len = Math.hypot(m.b[0] - m.a[0], m.b[1] - m.a[1]); const head = Math.min(len, m.w * 4.5);
    const back: Pt = [m.b[0] - Math.cos(ang) * head * 0.8, m.b[1] - Math.sin(ang) * head * 0.8];
    ctx.moveTo(m.a[0], m.a[1]); ctx.lineTo(back[0], back[1]); ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(m.b[0], m.b[1]);
    ctx.lineTo(m.b[0] - Math.cos(ang - 0.45) * head, m.b[1] - Math.sin(ang - 0.45) * head);
    ctx.lineTo(m.b[0] - Math.cos(ang + 0.45) * head, m.b[1] - Math.sin(ang + 0.45) * head);
    ctx.closePath(); ctx.fill();
  }
};

export const drawPicture = (ctx: CanvasRenderingContext2D, img: CanvasImageSource, e: Edit, k: number) => {
  ctx.setTransform(...matrix(e, k)); ctx.imageSmoothingQuality = 'high'; ctx.drawImage(img, 0, 0);
};
export const drawMarks = (ctx: CanvasRenderingContext2D, marks: Mark[], e: Edit, k: number) => {
  ctx.setTransform(...matrix(e, k)); marks.forEach((m) => drawMark(ctx, m));
};

/** The finished picture as a file. JPEG has no transparency, so it gets a white background. */
export const exportPicture = async (img: CanvasImageSource, e: Edit, type: 'image/jpeg' | 'image/png'): Promise<Blob> => {
  const { w, h } = outSize(e);
  const canvas = document.createElement('canvas'); canvas.width = w; canvas.height = h;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('canvas');
  if (type === 'image/jpeg') { ctx.fillStyle = '#ffffff'; ctx.fillRect(0, 0, w, h); }
  drawPicture(ctx, img, e, e.scale); drawMarks(ctx, e.marks, e, e.scale);
  const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, type, 0.92));
  canvas.width = 0; canvas.height = 0; // give the memory back now
  if (!blob || blob.type !== type) throw new Error('canvas');
  return blob;
};
