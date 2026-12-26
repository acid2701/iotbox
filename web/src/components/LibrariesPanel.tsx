import React, { useMemo, useState } from 'react';
import { CatalogLibrary } from '../types';
import { CheckIcon, CopyIcon, PlusIcon, SearchIcon } from './Icons';

// Hanya header yang decoder/perilaku utamanya sudah ada di crates/sim-core.
const SIMULATED_HEADERS = new Set([
  'Wire.h',
  'SPI.h',
  'Servo.h',
  'LiquidCrystal_I2C.h',
  'Adafruit_GFX.h',
  'Adafruit_SSD1306.h',
  'Keypad.h',
  'DHT.h',
  'TM1637Display.h',
  'RTClib.h',
  'Adafruit_NeoPixel.h',
  'MPU6050.h',
  'LedControl.h',
  'MFRC522.h',
  'Stepper.h',
]);

export function isSimulatedLibrary(headerName: string): boolean {
  return SIMULATED_HEADERS.has(headerName);
}

export function findIncludeLine(sketch: string, headerName: string): number | null {
  const escaped = headerName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const pattern = new RegExp(`^\\s*#\\s*include\\s*[<"]\\s*${escaped}\\s*[>"]`, 'i');
  const lines = sketch.split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    if (pattern.test(lines[i])) {
      return i + 1;
    }
  }
  return null;
}

export function insertIncludeInSketch(
  sketch: string,
  headerName: string,
): { sketch: string; line: number; inserted: boolean } {
  const existing = findIncludeLine(sketch, headerName);
  if (existing !== null) {
    return { sketch, line: existing, inserted: false };
  }

  const includeStmt = `#include <${headerName}>`;
  const lines = sketch.split(/\r?\n/);
  let insertAt = 0;

  // Sisipkan setelah komentar pembuka & daftar #include yang sudah ada.
  while (insertAt < lines.length) {
    const trimmed = lines[insertAt].trim();
    if (trimmed.startsWith('//') || trimmed.startsWith('#include')) {
      insertAt += 1;
      continue;
    }
    break;
  }

  const nextLines = [...lines];
  nextLines.splice(insertAt, 0, includeStmt);
  return {
    sketch: nextLines.join('\n'),
    line: insertAt + 1,
    inserted: true,
  };
}

interface Props {
  libraries: CatalogLibrary[];
  sketch: string;
  readOnly: boolean;
  onInsertInclude: (lib: CatalogLibrary) => void;
  onJumpToLine?: (line: number, col?: number) => void;
}

type FilterMode = 'all' | 'sim' | 'compile';

async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand('copy');
      document.body.removeChild(ta);
      return ok;
    } catch {
      return false;
    }
  }
}

export const LibrariesPanel: React.FC<Props> = ({
  libraries,
  sketch,
  readOnly,
  onInsertInclude,
  onJumpToLine,
}) => {
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<FilterMode>('all');
  const [copiedHeader, setCopiedHeader] = useState<string | null>(null);

  const counts = useMemo(() => {
    const sim = libraries.filter((lib) => isSimulatedLibrary(lib.headerName)).length;
    return { all: libraries.length, sim, compile: libraries.length - sim };
  }, [libraries]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return libraries.filter((lib) => {
      const sim = isSimulatedLibrary(lib.headerName);
      if (filter === 'sim' && !sim) return false;
      if (filter === 'compile' && sim) return false;
      if (!q) return true;
      return (
        lib.headerName.toLowerCase().includes(q) ||
        lib.cliName.toLowerCase().includes(q) ||
        lib.description.toLowerCase().includes(q)
      );
    });
  }, [libraries, query, filter]);

  async function handleCopy(headerName: string) {
    const ok = await copyText(`#include <${headerName}>`);
    if (!ok) return;
    setCopiedHeader(headerName);
    window.setTimeout(() => {
      setCopiedHeader((curr) => (curr === headerName ? null : curr));
    }, 1600);
  }

  return (
    <div className="lib-pane">
      <div className="lib-toolbar">
        <div className="lib-search-wrap">
          <SearchIcon size={13} className="lib-search-icon" />
          <input
            type="search"
            className="lib-search-input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Cari library (mis. Servo, DHT, OLED)..."
            aria-label="Cari library Arduino"
          />
        </div>
        <div className="lib-filter-row" role="group" aria-label="Filter dukungan library">
          <button
            type="button"
            className={`mini-btn ${filter === 'all' ? 'is-active' : ''}`}
            aria-pressed={filter === 'all'}
            onClick={() => setFilter('all')}
          >
            Semua ({counts.all})
          </button>
          <button
            type="button"
            className={`mini-btn ${filter === 'sim' ? 'is-active' : ''}`}
            aria-pressed={filter === 'sim'}
            onClick={() => setFilter('sim')}
          >
            Simulasi ({counts.sim})
          </button>
          <button
            type="button"
            className={`mini-btn ${filter === 'compile' ? 'is-active' : ''}`}
            aria-pressed={filter === 'compile'}
            onClick={() => setFilter('compile')}
          >
            Compile saja ({counts.compile})
          </button>
        </div>
      </div>

      <p className="lib-hint">
        Semua {counts.all} library siap dikompilasi ke <code>.hex</code>. Klik <strong>+ Sisipkan</strong> untuk menambahkan header ke <code>sketch.ino</code>.
      </p>

      {filtered.length === 0 ? (
        <div className="lib-empty">
          <p className="empty-hint">Tidak ada library yang cocok dengan pencarian.</p>
          <button
            type="button"
            className="mini-btn"
            onClick={() => {
              setQuery('');
              setFilter('all');
            }}
          >
            Reset Filter
          </button>
        </div>
      ) : (
        <div className="lib-grid">
          {filtered.map((lib) => {
            const simSupported = isSimulatedLibrary(lib.headerName);
            const includeLine = findIncludeLine(sketch, lib.headerName);
            const isCopied = copiedHeader === lib.headerName;

            return (
              <div key={lib.cliName} className={`lib-item ${includeLine !== null ? 'is-included' : ''}`}>
                <div className="lib-item-head">
                  <code className="lib-header">#include &lt;{lib.headerName}&gt;</code>
                  <span className={`comp-badge ${simSupported ? 'is-sim-badge' : 'is-compile-badge'}`}>
                    {simSupported ? 'Simulasi + Compile' : 'Compile saja'}
                  </span>
                </div>
                <p className="lib-desc">{lib.description}</p>
                <div className="lib-actions">
                  {includeLine !== null ? (
                    <button
                      type="button"
                      className="mini-btn is-accent"
                      title={`Lompat ke baris ${includeLine} di sketch.ino`}
                      aria-label={`Sudah terpasang, lompat ke baris ${includeLine} untuk ${lib.headerName}`}
                      onClick={() => onJumpToLine?.(includeLine, 1)}
                    >
                      <CheckIcon size={13} />
                      <span>Terpasang (B{includeLine})</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="mini-btn is-accent"
                      disabled={readOnly}
                      title={
                        readOnly
                          ? 'Proyek hanya-baca. Fork proyek untuk mengedit sketch.'
                          : `Sisipkan #include <${lib.headerName}> ke sketch.ino`
                      }
                      aria-label={`Sisipkan #include ${lib.headerName} ke sketch.ino`}
                      onClick={() => onInsertInclude(lib)}
                    >
                      <PlusIcon size={13} />
                      <span>Sisipkan</span>
                    </button>
                  )}
                  <button
                    type="button"
                    className="mini-btn"
                    aria-label={`Salin #include ${lib.headerName}`}
                    onClick={() => void handleCopy(lib.headerName)}
                  >
                    {isCopied ? <CheckIcon size={13} /> : <CopyIcon size={13} />}
                    <span>{isCopied ? 'Tersalin' : 'Salin'}</span>
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
