/** One PDF page: a JPEG and its size in pixels. */
export interface PdfPicture { jpeg: Uint8Array; w: number; h: number }

/** The long side of a page, in points (A4 is 842 long). */
const LONG = 842;

/**
 * A PDF with one picture on each page. Every page has the shape of its picture (no white margins), as long as an A4
 * sheet. JPEG data goes into the file as it is, so nothing is lost on the way.
 */
export const picturesToPdf = (pictures: PdfPicture[]): Uint8Array<ArrayBuffer> => {
  const enc = new TextEncoder();
  const parts: Uint8Array[] = []; const offsets: number[] = []; let size = 0;
  const put = (x: string | Uint8Array) => { const b = typeof x === 'string' ? enc.encode(x) : x; parts.push(b); size += b.length; };
  const obj = (n: number, body: () => void) => { offsets[n] = size; put(`${n} 0 obj\n`); body(); put('\nendobj\n'); };
  const num = (n: number) => String(Math.round(n * 100) / 100);

  put('%PDF-1.4\n'); put(new Uint8Array([0x25, 0xe2, 0xe3, 0xcf, 0xd3, 0x0a]));
  const page = (i: number) => 3 + i * 3; // each picture: page, its drawing, the picture itself
  obj(1, () => put('<< /Type /Catalog /Pages 2 0 R >>'));
  obj(2, () => put(`<< /Type /Pages /Count ${pictures.length} /Kids [${pictures.map((_, i) => `${page(i)} 0 R`).join(' ')}] >>`));
  pictures.forEach((p, i) => {
    const n = page(i); const k = LONG / Math.max(p.w, p.h); const w = num(p.w * k); const h = num(p.h * k);
    obj(n, () => put(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${w} ${h}] /Contents ${n + 1} 0 R /Resources << /XObject << /Im0 ${n + 2} 0 R >> >> >>`));
    const draw = `q ${w} 0 0 ${h} 0 0 cm /Im0 Do Q`;
    obj(n + 1, () => put(`<< /Length ${draw.length} >>\nstream\n${draw}\nendstream`));
    obj(n + 2, () => {
      put(`<< /Type /XObject /Subtype /Image /Width ${p.w} /Height ${p.h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${p.jpeg.length} >>\nstream\n`);
      put(p.jpeg); put('\nendstream');
    });
  });
  const count = 3 + pictures.length * 3; const xref = size;
  put(`xref\n0 ${count}\n0000000000 65535 f \n`);
  for (let n = 1; n < count; n++) put(`${String(offsets[n]).padStart(10, '0')} 00000 n \n`);
  put(`trailer\n<< /Size ${count} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`);

  const out = new Uint8Array(size); let at = 0;
  for (const b of parts) { out.set(b, at); at += b.length; }
  return out;
};
