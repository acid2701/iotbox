import React, { useEffect, useMemo, useRef, useState } from 'react';
import { DebugState } from '../types';
import { CloseIcon, PauseIcon, PlayIcon, RedoIcon, RotateCcwIcon, StepIntoIcon, UndoIcon } from './Icons';

interface DebugPanelProps {
  running: boolean;
  paused: boolean;
  debugState: DebugState | null;
  prevRegs: number[] | null;
  pinVoltages: Record<string, number>;
  breakpoints: number[];
  debugEpoch: number;
  onStartDebug: () => void;
  onTogglePause: () => void;
  onStep: () => void;
  onReset: () => void;
  onAddBreakpoint: (byteAddr: number) => void;
  onRemoveBreakpoint: (byteAddr: number) => void;
  onStepBack: () => void;
  onStepForward: () => void;
  onJumpSnapshot: (index: number) => void;
  onReadMemory: (start: number, len: number) => Uint8Array;
}

const SREG_FLAGS = [
  { bit: 7, label: 'I' },
  { bit: 6, label: 'T' },
  { bit: 5, label: 'H' },
  { bit: 4, label: 'S' },
  { bit: 3, label: 'V' },
  { bit: 2, label: 'N' },
  { bit: 1, label: 'Z' },
  { bit: 0, label: 'C' },
];

const MEM_PAGE_SIZE = 128;
const MEM_ROW_BYTES = 8;

function hex4(v: number): string {
  return `0x${v.toString(16).toUpperCase().padStart(4, '0')}`;
}

function hex2(v: number): string {
  return `0x${v.toString(16).toUpperCase().padStart(2, '0')}`;
}

function toAscii(byte: number): string {
  return byte >= 0x20 && byte <= 0x7e ? String.fromCharCode(byte) : '.';
}

export const DebugPanel: React.FC<DebugPanelProps> = ({
  running,
  paused,
  debugState,
  prevRegs,
  pinVoltages,
  breakpoints,
  debugEpoch,
  onStartDebug,
  onTogglePause,
  onStep,
  onReset,
  onAddBreakpoint,
  onRemoveBreakpoint,
  onStepBack,
  onStepForward,
  onJumpSnapshot,
  onReadMemory,
}) => {
  const [bpInput, setBpInput] = useState('');
  const [bpErr, setBpErr] = useState<string | null>(null);
  const [memStart, setMemStart] = useState(0x0100);
  const [memInput, setMemInput] = useState('0x0100');
  const [memErr, setMemErr] = useState<string | null>(null);
  const [memDiff, setMemDiff] = useState<Record<number, boolean>>({});
  const lastMemRef = useRef<{ epoch: number; start: number; bytes: Uint8Array } | null>(null);

  const dataLen = debugState?.dataLen ?? 0x0900;
  const sramStart = debugState?.sramStart ?? 0x0100;
  const historyLen = debugState?.historyLen ?? 0;
  const historyIndex = debugState?.historyIndex ?? 0;
  const maxStart = Math.max(0, dataLen - MEM_PAGE_SIZE);

  useEffect(() => {
    setMemStart(sramStart);
    setMemInput(hex4(sramStart));
    setMemErr(null);
    lastMemRef.current = null;
    setMemDiff({});
  }, [debugEpoch, sramStart]);

  const memBytes = useMemo(() => {
    if (!debugState) return new Uint8Array(0);
    return onReadMemory(memStart, MEM_PAGE_SIZE);
    // Re-read whenever execution advances, pauses, resets, or address window changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [debugState, memStart, debugEpoch]);

  useEffect(() => {
    if (!debugState || memBytes.length === 0) {
      setMemDiff({});
      return;
    }
    const prev = lastMemRef.current;
    const changed: Record<number, boolean> = {};
    if (prev && prev.epoch === debugEpoch && prev.start === memStart && prev.bytes.length === memBytes.length) {
      for (let i = 0; i < memBytes.length; i++) {
        if (prev.bytes[i] !== memBytes[i]) changed[i] = true;
      }
    }
    lastMemRef.current = { epoch: debugEpoch, start: memStart, bytes: new Uint8Array(memBytes) };
    setMemDiff(changed);
  }, [debugState, debugEpoch, memStart, memBytes]);

  const voltageEntries = useMemo(() => {
    return Object.entries(pinVoltages)
      .filter(([k]) => !k.includes(':'))
      .concat(
        Object.entries(pinVoltages)
          .filter(([k]) => k.includes(':'))
          .slice(0, 12),
      )
      .slice(0, 12);
  }, [pinVoltages]);

  function submitBp(e: React.FormEvent) {
    e.preventDefault();
    const raw = bpInput.trim().toLowerCase();
    if (!raw) return;
    const parsed = raw.startsWith('0x') ? parseInt(raw.slice(2), 16) : parseInt(raw, 16);
    if (!Number.isFinite(parsed) || parsed < 0 || parsed > 0x3ffff || parsed % 2 !== 0) {
      setBpErr('Gunakan alamat hex genap (contoh: 0x0006)');
      return;
    }
    setBpErr(null);
    onAddBreakpoint(parsed);
    setBpInput('');
  }

  function jumpMem(target: number) {
    const aligned = Math.max(0, Math.min(maxStart, target & ~0x07));
    setMemStart(aligned);
    setMemInput(hex4(aligned));
    setMemErr(null);
  }

  function submitMemAddr(e: React.FormEvent) {
    e.preventDefault();
    const raw = memInput.trim().toLowerCase();
    if (!raw) return;
    const parsed = raw.startsWith('0x') ? parseInt(raw.slice(2), 16) : parseInt(raw, 16);
    if (!Number.isFinite(parsed) || parsed < 0 || parsed >= dataLen) {
      setMemErr(`Gunakan hex 0x0000 sampai ${hex4(Math.max(0, dataLen - 1))}`);
      return;
    }
    jumpMem(parsed);
  }

  const memRows = useMemo(() => {
    const rows: { addr: number; bytes: number[]; offset: number }[] = [];
    for (let i = 0; i < memBytes.length; i += MEM_ROW_BYTES) {
      rows.push({
        addr: memStart + i,
        offset: i,
        bytes: Array.from(memBytes.slice(i, i + MEM_ROW_BYTES)),
      });
    }
    return rows;
  }, [memBytes, memStart]);

  const canStepBack = running && paused && historyLen > 1 && historyIndex > 0;
  const canStepForward = running && paused && historyLen > 1 && historyIndex < historyLen - 1;

  return (
    <div className="debug-panel">
      <div className="debug-toolbar">
        {!running ? (
          <button type="button" className="btn-primary debug-start-btn" onClick={onStartDebug}>
            <PlayIcon size={13} />
            <span>Mulai Debug (Pause di t=0)</span>
          </button>
        ) : (
          <>
            <button type="button" className="mini-btn icon-inline" onClick={onTogglePause}>
              {paused ? <PlayIcon size={12} /> : <PauseIcon size={12} />}
              <span>{paused ? 'Lanjut' : 'Pause'}</span>
            </button>
            <button
              type="button"
              className="mini-btn icon-inline"
              disabled={!paused}
              onClick={onStep}
              title="Jalankan tepat 1 instruksi AVR"
            >
              <StepIntoIcon size={12} />
              <span>Step</span>
            </button>
            <button type="button" className="mini-btn icon-inline" onClick={onReset} title="Reset MCU">
              <RotateCcwIcon size={12} />
              <span>Reset</span>
            </button>
          </>
        )}
      </div>

      {running && debugState && (
        <div className="tt-bar" aria-label="Riwayat Snapshot Debug">
          <button
            type="button"
            className="mini-btn icon-inline"
            disabled={!canStepBack}
            onClick={onStepBack}
            aria-label="Mundur ke snapshot sebelumnya"
            title="Mundur ke snapshot sebelumnya"
          >
            <UndoIcon size={12} />
            <span>Mundur</span>
          </button>
          <input
            type="range"
            className="tt-slider"
            min={0}
            max={Math.max(0, historyLen - 1)}
            value={Math.min(historyIndex, Math.max(0, historyLen - 1))}
            disabled={!paused || historyLen <= 1}
            onChange={(e) => onJumpSnapshot(Number(e.target.value))}
            aria-label="Pilih posisi snapshot waktu"
          />
          <button
            type="button"
            className="mini-btn icon-inline"
            disabled={!canStepForward}
            onClick={onStepForward}
            aria-label="Maju ke snapshot berikutnya"
            title="Maju ke snapshot berikutnya"
          >
            <span>Maju</span>
            <RedoIcon size={12} />
          </button>
          <span className="tt-count mono-num">
            {historyLen > 0 ? `${historyIndex + 1}/${historyLen}` : '0/0'}
          </span>
        </div>
      )}

      {debugState?.hitBreakpoint != null && (
        <div className="debug-bp-hit" role="status">
          Breakpoint tercapai di <code className="mono-num">{hex4(debugState.hitBreakpoint)}</code>
        </div>
      )}

      {!debugState ? (
        <p className="empty-hint">
          Tekan tombol <strong>Debug</strong> di bilah atas atau <strong>Mulai Debug</strong> untuk memeriksa register <code>r0-r31</code>, <code>PC</code>, <code>SP</code>, <code>SREG</code>, riwayat snapshot, dan hex dump RAM.
        </p>
      ) : (
        <>
          <div className="debug-summary">
            <div className="debug-stat">
              <span className="debug-stat-label">PC</span>
              <span className="debug-stat-val mono-num">{hex4(debugState.pcBytes)}</span>
            </div>
            <div className="debug-stat">
              <span className="debug-stat-label">SP</span>
              <span className="debug-stat-val mono-num">{hex4(debugState.sp)}</span>
            </div>
            <div className="debug-stat">
              <span className="debug-stat-label">Siklus</span>
              <span className="debug-stat-val mono-num">{debugState.cycles.toLocaleString('id-ID')}</span>
            </div>
            <div className="debug-stat debug-stat-wide">
              <span className="debug-stat-label">Instruksi ({hex4(debugState.opcode)})</span>
              <span className="debug-stat-val mono-num">{debugState.mnemonic}</span>
            </div>
          </div>

          <div className="sreg-row" aria-label="Status Register SREG">
            <span className="debug-sub-label">
              SREG <span className="debug-sub-hex mono-num">({hex2(debugState.sreg)})</span>
            </span>
            <div className="sreg-flags">
              {SREG_FLAGS.map((f) => {
                const on = ((debugState.sreg >> f.bit) & 1) === 1;
                return (
                  <span key={f.label} className={`sreg-flag mono-num ${on ? 'is-on' : ''}`}>
                    {f.label}
                  </span>
                );
              })}
            </div>
          </div>

          <div className="bp-section">
            <form className="bp-form" onSubmit={submitBp}>
              <input
                type="text"
                className="text-input bp-input mono-num"
                placeholder="Alamat BP (mis. 0x0006)"
                value={bpInput}
                onChange={(e) => setBpInput(e.target.value)}
                aria-label="Alamat hex breakpoint"
              />
              <button type="submit" className="mini-btn">
                + BP
              </button>
            </form>
            {bpErr && <div className="bp-error">{bpErr}</div>}
            {breakpoints.length > 0 && (
              <div className="bp-chips">
                {breakpoints.map((addr) => (
                  <span key={addr} className="bp-chip mono-num">
                    {hex4(addr)}
                    <button
                      type="button"
                      className="bp-chip-x"
                      aria-label={`Hapus breakpoint ${hex4(addr)}`}
                      onClick={() => onRemoveBreakpoint(addr)}
                    >
                      <CloseIcon size={11} />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>

          <div className="reg-section">
            <div className="debug-sub-label">Register AVR (r0-r31)</div>
            <div className="reg-grid">
              {debugState.regs.map((val, i) => {
                const changed = prevRegs ? prevRegs[i] !== val : false;
                return (
                  <div key={i} className={`reg-cell mono-num ${changed ? 'is-changed' : ''}`}>
                    <span className="reg-name">r{i}</span>
                    <span className="reg-val">{val.toString(16).toUpperCase().padStart(2, '0')}</span>
                  </div>
                );
              })}
            </div>
          </div>

          <div className="reg-section">
            <div className="memdump-head">
              <span className="debug-sub-label">
                Memori RAM / I/O{' '}
                <span className="debug-sub-hex mono-num">
                  (0x0000-{hex4(Math.max(0, dataLen - 1))})
                </span>
              </span>
              <div className="memdump-presets">
                <button
                  type="button"
                  className={`mini-btn memdump-preset ${memStart === sramStart ? 'is-active' : ''}`}
                  onClick={() => jumpMem(sramStart)}
                >
                  SRAM
                </button>
                <button
                  type="button"
                  className="mini-btn memdump-preset"
                  onClick={() => jumpMem(Math.max(0, debugState.sp - 0x40))}
                  title={`Lompat ke sekitar SP (${hex4(debugState.sp)})`}
                >
                  Stack
                </button>
                <button
                  type="button"
                  className={`mini-btn memdump-preset ${memStart === 0x0020 ? 'is-active' : ''}`}
                  onClick={() => jumpMem(0x0020)}
                >
                  I/O
                </button>
              </div>
            </div>

            <form className="memdump-nav" onSubmit={submitMemAddr}>
              <button
                type="button"
                className="mini-btn"
                disabled={memStart <= 0}
                aria-label="Halaman memori sebelumnya"
                onClick={() => jumpMem(memStart - MEM_PAGE_SIZE)}
              >
                &lt;
              </button>
              <input
                type="text"
                className="text-input bp-input mono-num"
                value={memInput}
                onChange={(e) => setMemInput(e.target.value)}
                aria-label="Alamat awal hex dump memori"
                placeholder="0x0100"
              />
              <button type="submit" className="mini-btn">
                Buka
              </button>
              <button
                type="button"
                className="mini-btn"
                disabled={memStart >= maxStart}
                aria-label="Halaman memori berikutnya"
                onClick={() => jumpMem(memStart + MEM_PAGE_SIZE)}
              >
                &gt;
              </button>
            </form>
            {memErr && <div className="bp-error">{memErr}</div>}

            {memRows.length === 0 ? (
              <p className="empty-hint">Tidak ada byte pada rentang alamat ini.</p>
            ) : (
              <div className="memdump-wrap" role="region" aria-label="Tabel hex dump memori AVR">
                <div className="memdump-table mono-num">
                  {memRows.map((row) => (
                    <div key={row.addr} className="memdump-row">
                      <span className="memdump-addr">{row.addr.toString(16).toUpperCase().padStart(4, '0')}</span>
                      <span className="memdump-bytes">
                        {row.bytes.map((b, j) => {
                          const idx = row.offset + j;
                          const absAddr = memStart + idx;
                          const isSp = absAddr === debugState.sp;
                          const isChanged = Boolean(memDiff[idx]);
                          return (
                            <span
                              key={j}
                              className={`memdump-byte ${isChanged ? 'is-changed' : ''} ${isSp ? 'is-sp' : ''}`}
                              title={`${hex4(absAddr)} = ${hex2(b)} (${b})${isSp ? ' [SP]' : ''}`}
                            >
                              {b.toString(16).toUpperCase().padStart(2, '0')}
                            </span>
                          );
                        })}
                      </span>
                      <span className="memdump-ascii">{row.bytes.map(toAscii).join('')}</span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>

          {voltageEntries.length > 0 && (
            <div className="reg-section">
              <div className="debug-sub-label">Tegangan Pin Terhubung</div>
              <div className="pin-volt-grid">
                {voltageEntries.map(([key, v]) => (
                  <div key={key} className="pin-volt-cell mono-num">
                    <span className="pin-volt-key" title={key}>
                      {key.split(':').pop()}
                    </span>
                    <span className="pin-volt-val">{v.toFixed(2)}V</span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </>
      )}
    </div>
  );
};
