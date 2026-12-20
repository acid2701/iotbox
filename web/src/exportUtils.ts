import { CatalogComponent, KanvasProject, ThemeMode } from './types';

export interface BomItem {
  typeId: string;
  name: string;
  category: string;
  qty: number;
}

export interface WiringRow {
  index: number;
  from: string;
  to: string;
  color: string;
}

const CAT_LABEL: Record<string, string> = {
  board: 'Mikrokontroler',
  basic: 'Dasar',
  output: 'Output',
  sensor: 'Sensor / Input',
};

function slugifyFile(title: string): string {
  const s = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 48);
  return s || 'proyek-iot';
}

function escapeHtml(str: string): string {
  return str
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function triggerDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1500);
}

export function buildBom(project: KanvasProject, catalog: CatalogComponent[]): BomItem[] {
  const specMap = new Map(catalog.map((c) => [c.id, c]));
  const counts = new Map<string, number>();
  for (const comp of project.circuit.components) {
    if (comp.typeId === 'NOTE') continue;
    counts.set(comp.typeId, (counts.get(comp.typeId) ?? 0) + 1);
  }
  const order: Record<string, number> = { board: 0, output: 1, sensor: 2, basic: 3 };
  return Array.from(counts.entries())
    .map(([typeId, qty]) => {
      const spec = specMap.get(typeId);
      return {
        typeId,
        name: spec?.name.id ?? typeId,
        category: spec ? (CAT_LABEL[spec.category] ?? spec.category) : 'Lainnya',
        qty,
      };
    })
    .sort((a, b) => {
      const ca = specMap.get(a.typeId)?.category ?? 'z';
      const cb = specMap.get(b.typeId)?.category ?? 'z';
      const diff = (order[ca] ?? 9) - (order[cb] ?? 9);
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    });
}

export function buildWiringRows(project: KanvasProject, catalog: CatalogComponent[]): WiringRow[] {
  const specMap = new Map(catalog.map((c) => [c.id, c]));
  const compMap = new Map(project.circuit.components.map((c) => [c.uid, c]));
  const labelPin = (uid: string, pinName: string) => {
    const comp = compMap.get(uid);
    if (!comp) return `${uid}:${pinName}`;
    const spec = specMap.get(comp.typeId);
    const pin = spec?.pins.find((p) => p.name === pinName);
    const cName = spec?.name.id ?? comp.typeId;
    return `${cName} (${uid}) · ${pin?.label || pinName}`;
  };
  return project.circuit.wires.map((w, i) => ({
    index: i + 1,
    from: labelPin(w.from.uid, w.from.pin),
    to: labelPin(w.to.uid, w.to.pin),
    color: w.color,
  }));
}

export function buildMarkdownReport(project: KanvasProject, catalog: CatalogComponent[]): string {
  const bom = buildBom(project, catalog);
  const wires = buildWiringRows(project, catalog);
  const totalParts = bom.reduce((sum, item) => sum + item.qty, 0);
  const dateStr = new Date().toISOString().slice(0, 10);

  const lines: string[] = [
    `# ${project.title}`,
    '',
    `- **Board:** \`${project.board}\``,
    `- **Tanggal:** ${dateStr}`,
    `- **Total Komponen:** ${totalParts} unit (${bom.length} jenis)`,
    `- **Total Kabel:** ${wires.length}`,
    '',
    '## Auto-BOM (Daftar Komponen)',
    '',
  ];
  if (bom.length === 0) {
    lines.push('_Belum ada komponen di rangkaian._');
  } else {
    lines.push('| Komponen | Kode | Kategori | Jumlah |', '| :--- | :--- | :--- | ---: |');
    for (const item of bom) {
      lines.push(`| ${item.name} | \`${item.typeId}\` | ${item.category} | ${item.qty} |`);
    }
  }

  lines.push('', '## Tabel Pengkabelan', '');
  if (wires.length === 0) {
    lines.push('_Belum ada koneksi kabel._');
  } else {
    lines.push('| # | Dari | Ke | Warna |', '| ---: | :--- | :--- | :--- |');
    for (const row of wires) {
      lines.push(`| ${row.index} | ${row.from} | ${row.to} | \`${row.color}\` |`);
    }
  }

  lines.push('', '## Kode `sketch.ino`', '', '```cpp', project.sketch.trimEnd(), '```', '');
  return lines.join('\n');
}

export function exportMarkdown(project: KanvasProject, catalog: CatalogComponent[]) {
  const md = buildMarkdownReport(project, catalog);
  triggerDownload(
    new Blob([md], { type: 'text/markdown;charset=utf-8' }),
    `${slugifyFile(project.title)}.md`,
  );
}

/** Kloning SVG kanvas dengan viewBox pas & warna CSS teresolusi untuk ekspor mandiri. */
export function buildCircuitSvgString(
  svgEl: SVGSVGElement | null,
  theme: ThemeMode,
): { svg: string; width: number; height: number } | null {
  if (!svgEl) return null;
  const contentGroup = svgEl.querySelector('g') as SVGGElement | null;
  let minX = 0;
  let minY = 0;
  let w = 800;
  let h = 500;
  if (contentGroup) {
    try {
      const box = contentGroup.getBBox();
      if (box.width > 4 && box.height > 4) {
        const pad = 28;
        minX = Math.floor(box.x - pad);
        minY = Math.floor(box.y - pad);
        w = Math.ceil(box.width + pad * 2);
        h = Math.ceil(box.height + pad * 2);
      }
    } catch {
      // Fallback ukuran default bila getBBox gagal
    }
  }

  const cs = getComputedStyle(document.documentElement);
  const bg = cs.getPropertyValue('--circuit-bg').trim() || (theme === 'dark' ? '#12151a' : '#f3f4f6');

  const clone = svgEl.cloneNode(true) as SVGSVGElement;
  clone.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
  clone.setAttribute('viewBox', `${minX} ${minY} ${w} ${h}`);
  clone.setAttribute('width', String(w));
  clone.setAttribute('height', String(h));
  clone.removeAttribute('class');
  clone.removeAttribute('style');

  // Hapus latar grid layar penuh lama lalu ganti rect pas dengan viewBox
  clone.querySelectorAll('rect[data-bg="1"]').forEach((r) => r.remove());
  const innerGroup = clone.querySelector('g');
  if (innerGroup) {
    innerGroup.removeAttribute('transform');
    const bgRect = document.createElementNS('http://www.w3.org/2000/svg', 'rect');
    bgRect.setAttribute('x', String(minX));
    bgRect.setAttribute('y', String(minY));
    bgRect.setAttribute('width', String(w));
    bgRect.setAttribute('height', String(h));
    bgRect.setAttribute('fill', bg);
    clone.insertBefore(bgRect, innerGroup);
  }

  let raw = new XMLSerializer().serializeToString(clone);
  raw = raw.replace(/var\((--[a-zA-Z0-9_-]+)\)/g, (_m, varName: string) => {
    const val = cs.getPropertyValue(varName).trim();
    return val || (theme === 'dark' ? '#f7f8f8' : '#111315');
  });

  return { svg: `<?xml version="1.0" encoding="UTF-8"?>\n${raw}`, width: w, height: h };
}

export function exportCircuitSvg(svgEl: SVGSVGElement | null, title: string, theme: ThemeMode): boolean {
  const built = buildCircuitSvgString(svgEl, theme);
  if (!built) return false;
  triggerDownload(
    new Blob([built.svg], { type: 'image/svg+xml;charset=utf-8' }),
    `${slugifyFile(title)}.svg`,
  );
  return true;
}

export async function exportCircuitPng(
  svgEl: SVGSVGElement | null,
  title: string,
  theme: ThemeMode,
): Promise<boolean> {
  const built = buildCircuitSvgString(svgEl, theme);
  if (!built) return false;
  const scale = Math.min(2, Math.max(1, 2400 / Math.max(built.width, built.height)));
  const cw = Math.max(1, Math.round(built.width * scale));
  const ch = Math.max(1, Math.round(built.height * scale));
  const blob = new Blob([built.svg], { type: 'image/svg+xml;charset=utf-8' });
  const url = URL.createObjectURL(blob);

  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error('Gagal merender gambar SVG ke PNG.'));
      el.src = url;
    });
    const canvas = document.createElement('canvas');
    canvas.width = cw;
    canvas.height = ch;
    const ctx = canvas.getContext('2d');
    if (!ctx) return false;
    ctx.drawImage(img, 0, 0, cw, ch);
    const pngBlob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
    if (!pngBlob) return false;
    triggerDownload(pngBlob, `${slugifyFile(title)}.png`);
    return true;
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function exportPdfReport(
  project: KanvasProject,
  catalog: CatalogComponent[],
  svgEl: SVGSVGElement | null,
): boolean {
  const win = window.open('', '_blank', 'width=920,height=720');
  if (!win) return false;
  const bom = buildBom(project, catalog);
  const wires = buildWiringRows(project, catalog);
  const svgBuilt = buildCircuitSvgString(svgEl, 'light');
  const dateStr = new Date().toISOString().slice(0, 10);

  const bomRows =
    bom.length === 0
      ? '<tr><td colspan="4">Belum ada komponen di rangkaian.</td></tr>'
      : bom
          .map(
            (i) =>
              `<tr><td>${escapeHtml(i.name)}</td><td><code>${escapeHtml(i.typeId)}</code></td><td>${escapeHtml(i.category)}</td><td style="text-align:right">${i.qty}</td></tr>`,
          )
          .join('');

  const wireRows =
    wires.length === 0
      ? '<tr><td colspan="4">Belum ada koneksi kabel.</td></tr>'
      : wires
          .map(
            (r) =>
              `<tr><td style="text-align:right">${r.index}</td><td>${escapeHtml(r.from)}</td><td>${escapeHtml(r.to)}</td><td><code>${escapeHtml(r.color)}</code></td></tr>`,
          )
          .join('');

  const svgMarkup = svgBuilt
    ? `<div class="diagram">${svgBuilt.svg.replace(/^<\?xml[^>]*>\s*/, '')}</div>`
    : '<p><em>Diagram rangkaian belum tersedia.</em></p>';

  win.document.open();
  win.document.write(`<!doctype html>
<html lang="id">
<head>
<meta charset="utf-8" />
<title>${escapeHtml(project.title)} - Laporan Simulator IoT</title>
<style>
  body { font-family: Inter, system-ui, -apple-system, sans-serif; color: #111315; margin: 28px; line-height: 1.45; }
  h1 { font-size: 20px; margin: 0 0 6px; }
  h2 { font-size: 14px; margin: 20px 0 8px; border-bottom: 1px solid #d1d5db; padding-bottom: 4px; }
  .meta { font-size: 12px; color: #4b5563; margin-bottom: 16px; }
  .diagram { border: 1px solid #d1d5db; border-radius: 6px; padding: 10px; background: #f3f4f6; text-align: center; }
  .diagram svg { max-width: 100%; height: auto; max-height: 360px; }
  table { width: 100%; border-collapse: collapse; font-size: 12px; }
  th, td { border: 1px solid #e5e7eb; padding: 6px 8px; text-align: left; }
  th { background: #f3f4f6; }
  pre { background: #f8fafc; border: 1px solid #e2e8f0; border-radius: 6px; padding: 10px; font-family: "JetBrains Mono", ui-monospace, monospace; font-size: 11px; white-space: pre-wrap; word-break: break-word; }
  @media print { body { margin: 12mm; } button { display: none; } }
</style>
</head>
<body>
  <button onclick="window.print()" style="margin-bottom:14px;padding:6px 12px;cursor:pointer">Cetak / Simpan sebagai PDF</button>
  <h1>${escapeHtml(project.title)}</h1>
  <div class="meta">Board: <code>${escapeHtml(project.board)}</code> · Tanggal: ${dateStr} · Komponen: ${bom.reduce((a, b) => a + b.qty, 0)} · Kabel: ${wires.length}</div>
  <h2>Skema Rangkaian</h2>
  ${svgMarkup}
  <h2>Auto-BOM (Daftar Komponen)</h2>
  <table><thead><tr><th>Komponen</th><th>Kode</th><th>Kategori</th><th style="text-align:right">Jumlah</th></tr></thead><tbody>${bomRows}</tbody></table>
  <h2>Tabel Pengkabelan</h2>
  <table><thead><tr><th style="text-align:right">#</th><th>Dari</th><th>Ke</th><th>Warna</th></tr></thead><tbody>${wireRows}</tbody></table>
  <h2>Kode sketch.ino</h2>
  <pre>${escapeHtml(project.sketch)}</pre>
  <script>setTimeout(function(){window.print();}, 250);</script>
</body>
</html>`);
  win.document.close();
  return true;
}

// Tabel CRC-32 standar untuk bundel ZIP tanpa dependensi eksternal
const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
    t[i] = c >>> 0;
  }
  return t;
})();

function crc32(buf: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

/** Pembuat arsip ZIP (metode STORE / tanpa kompresi) ringan di browser. */
export function buildZipBlob(entries: Array<{ name: string; data: Uint8Array }>): Blob {
  const enc = new TextEncoder();
  const locals: Uint8Array[] = [];
  const centrals: Uint8Array[] = [];
  let offset = 0;

  for (const entry of entries) {
    const nameBytes = enc.encode(entry.name);
    const data = entry.data;
    const crc = crc32(data);

    const lh = new Uint8Array(30 + nameBytes.length);
    const lv = new DataView(lh.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(4, 20, true);
    lv.setUint16(6, 0x0800, true); // UTF-8
    lv.setUint16(8, 0, true); // STORE
    lv.setUint32(14, crc, true);
    lv.setUint32(18, data.length, true);
    lv.setUint32(22, data.length, true);
    lv.setUint16(26, nameBytes.length, true);
    lh.set(nameBytes, 30);
    locals.push(lh, data);

    const ch = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(ch.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(4, 20, true);
    cv.setUint16(6, 20, true);
    cv.setUint16(8, 0x0800, true);
    cv.setUint16(10, 0, true);
    cv.setUint32(16, crc, true);
    cv.setUint32(20, data.length, true);
    cv.setUint32(24, data.length, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint32(42, offset, true);
    ch.set(nameBytes, 46);
    centrals.push(ch);

    offset += lh.length + data.length;
  }

  const centralSize = centrals.reduce((s, a) => s + a.length, 0);
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, centralSize, true);
  ev.setUint32(16, offset, true);

  return new Blob([...locals, ...centrals, eocd] as BlobPart[], { type: 'application/zip' });
}

export function exportProjectZip(
  project: KanvasProject,
  catalog: CatalogComponent[],
  svgEl: SVGSVGElement | null,
  theme: ThemeMode,
  hex: string | null,
) {
  const enc = new TextEncoder();
  const entries: Array<{ name: string; data: Uint8Array }> = [
    { name: 'sketch.ino', data: enc.encode(project.sketch) },
    { name: 'project.kanvas.json', data: enc.encode(JSON.stringify(project, null, 2)) },
    { name: 'BOM.md', data: enc.encode(buildMarkdownReport(project, catalog)) },
  ];
  const svgBuilt = buildCircuitSvgString(svgEl, theme);
  if (svgBuilt) {
    entries.push({ name: 'circuit.svg', data: enc.encode(svgBuilt.svg) });
  }
  if (hex) {
    entries.push({ name: 'firmware.hex', data: enc.encode(hex) });
  }
  triggerDownload(buildZipBlob(entries), `${slugifyFile(project.title)}.zip`);
}
