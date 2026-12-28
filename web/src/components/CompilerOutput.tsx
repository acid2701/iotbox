import React, { useEffect, useMemo, useState } from 'react';
import { CompileResult, KanvasProject } from '../types';
import {
  AlertCircleIcon,
  CheckCircleIcon,
  CheckIcon,
  ChevronDownIcon,
  CloseIcon,
  CompileBoltIcon,
  CopyIcon,
  DownloadIcon,
} from './Icons';

interface Props {
  compiling: boolean;
  board: KanvasProject['board'];
  result: CompileResult | null;
  readOnly?: boolean;
  onCompile: () => void;
  onDownloadHex: () => void;
  onJumpToLine?: (line: number, col?: number) => void;
}

interface MemUsage {
  used: number;
  max: number;
  pct: number;
}

interface CompilerDiagnostic {
  line: number;
  col: number;
  severity: 'error' | 'warning';
  message: string;
}

const BOARD_LABELS: Record<KanvasProject['board'], string> = {
  'arduino:avr:uno': 'Arduino UNO',
  'arduino:avr:nano': 'Arduino Nano',
  'arduino:avr:mega': 'Arduino Mega 2560',
  'esp8266:esp8266:nodemcuv2': 'NodeMCU ESP8266',
  'esp8266:esp8266:d1_mini': 'Wemos D1 Mini',
  'esp32:esp32:esp32': 'ESP32 DevKit V1',
  'esp32:esp32:esp32cam': 'ESP32-CAM',
  'rp2040:rp2040:rpipico': 'Raspberry Pi Pico',
  'STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8': 'STM32 Blue Pill',
};

function formatInt(n: number): string {
  return n.toLocaleString('id-ID');
}

function formatHexSize(chars: number): string {
  if (chars >= 1024) {
    return `${(chars / 1024).toFixed(1)} KB .hex`;
  }
  return `${chars} B .hex`;
}

function formatBinSizeFromBase64(b64: string): string {
  const pad = b64.endsWith('==') ? 2 : b64.endsWith('=') ? 1 : 0;
  const bytes = Math.max(0, Math.floor((b64.length * 3) / 4) - pad);
  if (bytes >= 1024) {
    return `${(bytes / 1024).toFixed(1)} KB .bin`;
  }
  return `${bytes} B .bin`;
}

function parseMemoryUsage(stdout: string): { flash: MemUsage | null; sram: MemUsage | null } {
  const flashMatch =
    stdout.match(
      /Sketch uses\s+(\d+)\s+bytes\s+\((\d+)%\)\s+of program storage space\.\s+Maximum is\s+(\d+)\s+bytes/i,
    ) ?? stdout.match(/Code in flash[^\n]*?used\s+(\d+)\s*\/\s*(\d+)\s*bytes\s*\((\d+)%\)/i);
  const sramMatch =
    stdout.match(
      /Global variables use\s+(\d+)\s+bytes\s+\((\d+)%\)\s+of dynamic memory.*?Maximum is\s+(\d+)\s+bytes/i,
    ) ?? stdout.match(/Variables and constants in RAM[^\n]*?used\s+(\d+)\s*\/\s*(\d+)\s*bytes\s*\((\d+)%\)/i);
  const toMem = (m: RegExpMatchArray | null): MemUsage | null => {
    if (!m) return null;
    const isEsp = m[0].startsWith('Code in flash') || m[0].startsWith('Variables and constants in RAM');
    return isEsp
      ? { used: Number(m[1]), max: Number(m[2]), pct: Number(m[3]) }
      : { used: Number(m[1]), pct: Number(m[2]), max: Number(m[3]) };
  };
  return {
    flash: toMem(flashMatch),
    sram: toMem(sramMatch),
  };
}

function parseDiagnostics(stderr: string): CompilerDiagnostic[] {
  const items: CompilerDiagnostic[] = [];
  const seen = new Set<string>();
  for (const rawLine of stderr.split(/\r?\n/)) {
    const m = rawLine.match(
      /^(?:sketch\.ino|[\w.-]+\.(?:ino|cpp|h)):(\d+):(\d+):\s*(fatal error|error|warning):\s*(.+)$/i,
    );
    if (!m) continue;
    const severity = m[3].toLowerCase().includes('warning') ? 'warning' : 'error';
    const line = Number(m[1]);
    const col = Number(m[2]);
    const message = m[4].trim();
    const key = `${line}:${col}:${severity}:${message}`;
    if (seen.has(key)) continue;
    seen.add(key);
    items.push({ line, col, severity, message });
  }
  return items;
}

function barToneClass(pct: number): string {
  if (pct >= 90) return 'is-danger';
  if (pct >= 75) return 'is-warn';
  return 'is-ok';
}

export const CompilerOutput: React.FC<Props> = ({
  compiling,
  board,
  result,
  readOnly = false,
  onCompile,
  onDownloadHex,
  onJumpToLine,
}) => {
  const [showLog, setShowLog] = useState(false);
  const [copied, setCopied] = useState(false);
  const [bannerDismissed, setBannerDismissed] = useState(false);
  const [fallbackErrDismissed, setFallbackErrDismissed] = useState(false);

  useEffect(() => {
    setBannerDismissed(false);
    setFallbackErrDismissed(false);
  }, [result]);

  const boardLabel = BOARD_LABELS[board] ?? board;
  const mem = useMemo(
    () => (result ? parseMemoryUsage(`${result.stdout}\n${result.stderr}`) : { flash: null, sram: null }),
    [result],
  );
  const diagnostics = useMemo(
    () => (result && !result.ok ? parseDiagnostics(result.stderr) : []),
    [result],
  );

  const rawLog = useMemo(() => {
    if (!result) return '';
    if (result.stderr.trim()) return result.stderr.trim();
    return result.stdout.trim();
  }, [result]);

  async function handleCopyLog() {
    if (!rawLog) return;
    try {
      await navigator.clipboard.writeText(rawLog);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Abaikan jika izin clipboard dibatasi
    }
  }

  if (compiling) {
    return (
      <div className="compile-loading-card" role="status" aria-live="polite">
        <div className="compile-loading-head">
          <span className="compile-spinner" aria-hidden="true" />
          <span>Mengompilasi <code>sketch.ino</code> untuk <strong>{boardLabel}</strong>...</span>
        </div>
        <div className="compile-progress-track" aria-hidden="true">
          <div className="compile-progress-bar" />
        </div>
      </div>
    );
  }

  if (!result) {
    return (
      <div className="compile-empty-card">
        <div className="compile-empty-head">
          <span className="comp-badge">{boardLabel}</span>
          <span className="compile-empty-title">Siap dikompilasi</span>
        </div>
        <p className="empty-hint">
          Jalankan compile untuk memeriksa kode, melihat pemakaian memori Flash &amp; RAM, serta menyiapkan berkas firmware (<code>.hex</code> / <code>.bin</code>).
        </p>
        {!readOnly && (
          <div>
            <button type="button" className="btn-secondary" onClick={onCompile}>
              <CompileBoltIcon size={14} />
              <span>Compile Sekarang</span>
            </button>
          </div>
        )}
      </div>
    );
  }

  const logVisible = showLog || (!result.ok && diagnostics.length === 0 && Boolean(rawLog));

  return (
    <div className="compile-report">
      {!bannerDismissed && (
        <div className={`status-banner ${result.ok ? 'is-ok' : 'is-error'}`} role="status">
          <span className="icon-inline">
            {result.ok ? <CheckCircleIcon size={15} /> : <AlertCircleIcon size={15} />}
            <span>{result.ok ? 'Compile Berhasil' : 'Compile Gagal'}</span>
            <span className="compile-board-tag">{BOARD_LABELS[result.board as KanvasProject['board']] ?? result.board}</span>
          </span>
          <span className="mono-num">
            {result.durationMs} ms
            {result.hex
              ? ` · ${formatHexSize(result.hex.length)}`
              : result.binBase64
                ? ` · ${formatBinSizeFromBase64(result.binBase64)}`
                : ''}
          </span>
          <button
            type="button"
            className="banner-close-btn"
            aria-label="Tutup notifikasi hasil compile"
            title="Tutup notifikasi"
            onClick={() => setBannerDismissed(true)}
          >
            <CloseIcon size={13} />
          </button>
        </div>
      )}

      {(result.ok || rawLog) && (
        <div className="compile-actions">
          {result.ok && (result.hex || result.binBase64) && (
            <button type="button" className="mini-btn is-accent" onClick={onDownloadHex}>
              <DownloadIcon size={13} />
              <span>{result.hex ? 'Unduh .hex' : result.board.startsWith('rp2040:') ? 'Unduh .uf2' : 'Unduh .bin'}</span>
            </button>
          )}
          {rawLog && (
            <button type="button" className="mini-btn" onClick={handleCopyLog}>
              {copied ? <CheckIcon size={13} /> : <CopyIcon size={13} />}
              <span>{copied ? 'Tersalin' : 'Salin Log'}</span>
            </button>
          )}
          {rawLog && (
            <button
              type="button"
              className="mini-btn"
              aria-expanded={logVisible}
              onClick={() => setShowLog((v) => !v)}
            >
              <ChevronDownIcon
                size={13}
                className={logVisible ? 'chevron-rotated' : undefined}
              />
              <span>{logVisible ? 'Sembunyikan Log' : 'Detail Log'}</span>
            </button>
          )}
        </div>
      )}

      {result.ok && !result.board.startsWith('arduino:avr:') && (
        <div className="status-banner is-warn" role="status">
          <span>
            Compile {(BOARD_LABELS as Record<string, string>)[result.board] ?? result.board} menghasilkan berkas <code>{result.board.startsWith('rp2040:') ? '.uf2' : '.bin'}</code>. Simulasi WASM saat ini hanya mendukung board AVR (UNO/Nano/Mega).
          </span>
        </div>
      )}

      {result.ok && (mem.flash || mem.sram) && (
        <div className="mem-grid">
          {mem.flash && (
            <div className="mem-card">
              <div className="mem-row">
                <span className="mem-label">Flash (Program)</span>
                <span className="mem-val mono-num">
                  {formatInt(mem.flash.used)} / {formatInt(mem.flash.max)} B ({mem.flash.pct}%)
                </span>
              </div>
              <div
                className="mem-bar-track"
                role="progressbar"
                aria-label="Pemakaian memori Flash"
                aria-valuenow={mem.flash.pct}
                aria-valuemin={0}
                aria-valuemax={100}
              >
                <div
                  className={`mem-bar-fill ${barToneClass(mem.flash.pct)}`}
                  style={{ width: `${Math.min(100, Math.max(2, mem.flash.pct))}%` }}
                />
              </div>
            </div>
          )}
          {mem.sram && (
            <div className="mem-card">
              <div className="mem-row">
                <span className="mem-label">RAM (Variabel Global)</span>
                <span className="mem-val mono-num">
                  {formatInt(mem.sram.used)} / {formatInt(mem.sram.max)} B ({mem.sram.pct}%)
                </span>
              </div>
              <div
                className="mem-bar-track"
                role="progressbar"
                aria-label="Pemakaian memori RAM"
                aria-valuenow={mem.sram.pct}
                aria-valuemin={0}
                aria-valuemax={100}
              >
                <div
                  className={`mem-bar-fill ${barToneClass(mem.sram.pct)}`}
                  style={{ width: `${Math.min(100, Math.max(2, mem.sram.pct))}%` }}
                />
              </div>
            </div>
          )}
        </div>
      )}

      {!result.ok && diagnostics.length > 0 && (
        <div className="diag-list" role="list" aria-label="Daftar error dan peringatan compiler">
          {diagnostics.map((d, idx) => (
            <button
              key={`${d.line}-${d.col}-${idx}`}
              type="button"
              className={`diag-item ${d.severity === 'warning' ? 'is-warn' : 'is-error'}`}
              title={`Lompat ke baris ${d.line}, kolom ${d.col} di editor`}
              onClick={() => onJumpToLine?.(d.line, d.col)}
            >
              <span className="diag-loc mono-num">
                Baris {d.line}:{d.col}
              </span>
              <span className="diag-msg">{d.message}</span>
            </button>
          ))}
        </div>
      )}

      {!result.ok && diagnostics.length === 0 && result.error && !fallbackErrDismissed && (
        <div className="compile-err-msg" role="alert">
          <span>{result.error}</span>
          <button
            type="button"
            className="banner-close-btn"
            aria-label="Tutup pesan error compiler"
            title="Tutup pesan error"
            onClick={() => setFallbackErrDismissed(true)}
          >
            <CloseIcon size={13} />
          </button>
        </div>
      )}

      {logVisible && rawLog && (
        <pre className="console-log">{rawLog}</pre>
      )}
    </div>
  );
};
