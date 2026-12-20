import React, { useMemo, useState } from 'react';
import { DebugState } from '../types';
import { CloseIcon, PauseIcon, PlayIcon, RotateCcwIcon, StepIntoIcon } from './Icons';

interface DebugPanelProps {
  running: boolean;
  paused: boolean;
  debugState: DebugState | null;
  prevRegs: number[] | null;
  pinVoltages: Record<string, number>;
  breakpoints: number[];
  onStartDebug: () => void;
  onTogglePause: () => void;
  onStep: () => void;
  onReset: () => void;
  onAddBreakpoint: (byteAddr: number) => void;
  onRemoveBreakpoint: (byteAddr: number) => void;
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

function hex4(v: number): string {
  return `0x${v.toString(16).toUpperCase().padStart(4, '0')}`;
}

function hex2(v: number): string {
  return `0x${v.toString(16).toUpperCase().padStart(2, '0')}`;
}

export const DebugPanel: React.FC<DebugPanelProps> = ({
  running,
  paused,
  debugState,
  prevRegs,
  pinVoltages,
  breakpoints,
  onStartDebug,
  onTogglePause,
  onStep,
  onReset,
  onAddBreakpoint,
  onRemoveBreakpoint,
}) => {
  const [bpInput, setBpInput] = useState('');
  const [bpErr, setBpErr] = useState<string | null>(null);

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

      {debugState?.hitBreakpoint != null && (
        <div className="debug-bp-hit" role="status">
          Breakpoint tercapai di <code className="mono-num">{hex4(debugState.hitBreakpoint)}</code>
        </div>
      )}

      {!debugState ? (
        <p className="empty-hint">
          Tekan tombol <strong>Debug</strong> di bilah atas atau <strong>Mulai Debug</strong> untuk memeriksa register <code>r0–r31</code>, <code>PC</code>, <code>SP</code>, <code>SREG</code>, dan breakpoint.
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
            <div className="debug-sub-label">Register AVR (r0–r31)</div>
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
