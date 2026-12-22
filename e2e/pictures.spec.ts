import { test, expect } from '@playwright/test';
import { cropTo, newEdit, outSize, rotate, toPicture, toView, viewSize, type Edit, type Rot } from '../src/ui/lib/imageEdit';
import { picturesToPdf } from '../src/ui/lib/imagesPdf';

// Pure function tests: no app needed.
test.describe('picture editing geometry', () => {
  const e: Edit = { crop: { x: 10, y: 20, w: 100, h: 60 }, rot: 0, scale: 1, marks: [] };

  test('a point goes to the screen and back, in every rotation', () => {
    for (const rot of [0, 90, 180, 270] as Rot[]) {
      const r = { ...e, rot }; const v = viewSize(r);
      const [x, y] = toView(r, [35, 41]); const back = toPicture(r, [x, y]);
      expect(back[0]).toBeCloseTo(35); expect(back[1]).toBeCloseTo(41);
      expect(x).toBeGreaterThan(0); expect(x).toBeLessThan(v.w); expect(y).toBeGreaterThan(0); expect(y).toBeLessThan(v.h);
    }
  });

  test('rotating clockwise puts the top left corner at the top right', () => {
    const r = rotate(e);
    expect(viewSize(r)).toEqual({ w: 60, h: 100 });
    const [x, y] = toView(r, [10, 20]);
    expect([x, y]).toEqual([60, 0]);
    expect(rotate(rotate(rotate(r))).rot).toBe(0);
  });

  test('cropping a rotated picture cuts the part that is seen', () => {
    const r = cropTo(rotate(newEdit(400, 300)), { x: 0, y: 0, w: 100, h: 200 }); // view is 300 x 400
    expect(viewSize(r)).toEqual({ w: 100, h: 200 });
    expect(r.crop).toEqual({ x: 0, y: 200, w: 200, h: 100 }); // left of the view = bottom of the picture
  });

  test('a frame outside the picture is limited to it; size follows the scale', () => {
    const r = cropTo(newEdit(400, 300), { x: 350, y: -50, w: 500, h: 100 });
    expect(r.crop).toEqual({ x: 350, y: 0, w: 50, h: 50 });
    expect(outSize({ ...r, scale: 0.5 })).toEqual({ w: 25, h: 25 });
  });
});

test('PDF from pictures: the file table points at the objects, one page for each picture', () => {
  const jpeg = new Uint8Array([0xff, 0xd8, 1, 2, 3, 0xff, 0xd9]);
  const pdf = picturesToPdf([{ jpeg, w: 400, h: 300 }, { jpeg, w: 300, h: 600 }]);
  const text = Buffer.from(pdf).toString('latin1');
  expect(text.startsWith('%PDF-1.4')).toBe(true);
  expect(text).toContain('/Count 2');
  expect(text).toContain('/MediaBox [0 0 842 631.5]');
  expect(text).toContain('/MediaBox [0 0 421 842]');
  const xref = Number(/startxref\n(\d+)/.exec(text)![1]);
  expect(text.slice(xref, xref + 4)).toBe('xref');
  const rows = [...text.slice(xref).matchAll(/^(\d{10}) 00000 n $/gm)].map((m) => Number(m[1]));
  expect(rows).toHaveLength(8);
  rows.forEach((at, i) => expect(text.slice(at, at + 8).startsWith(`${i + 1} 0 obj`)).toBe(true));
});
