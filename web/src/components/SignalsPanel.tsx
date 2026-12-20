import React, { useMemo, useState } from 'react';
import { LogicEvent, ProtoEvent } from '../types';
import { DownloadIcon, PauseIcon, PlayIcon } from './Icons';

interface SignalsPanelProps {
  events: LogicEvent[];
  proto: ProtoEvent[];
  currentMask: number;
  cycles: number;
  running: boolean;
  frozen: boolean;
  onToggleFreeze: () => void;
  onClear: () => void;
}

const CHANNEL_DEFS: Array<{ bit: number; label: string; alias?: string }> = [
  ...Array.from({ length: 14 }, (_, i) => ({
    bit: i,
    label: `D${i}`,
    alias: i === 0 ? 'RX' : i === 1 ? 'TX' : i === 10 ? 'SS' : i === 11 ? 'MOSI' : i === 12 ? 'MISO' : i === 13 ? 'SCK' : undefined,
  })),
  ...Array.from({ length: 6 }, (_, i) => ({
    bit: 14 + i,
    label: `A${i}`,
    alias: i === 4 ? 'SDA' : i === 5 ? 'SCL' : undefined,
  })),
];

type ChannelGroup = 'active' | 'd0_7' | 'd8_13' | 'a0_5' | 'all';
type BusFilter = 'all' | 'I2C' | 'SPI' | 'UART';

function vcdSymbol(idx: number): string {
  // Karakter ASCII valid IEEE 1364 (33..126)
  return String.fromCharCode(33 + idx);
}

function buildVcd(events: LogicEvent[], currentMask: number, endCycles: number): string {
  const now = new Date().toISOString();
  const lines: string[] = [
    `$date ${now} $end`,
    '$version iotbox-logic-analyzer 0.4.5 $end',
    '$timescale 1ns $end',
    '$scope module arduino $end',
  ];
  for (const ch of CHANNEL_DEFS) {
    const name = ch.alias ? `${ch.label}_${ch.alias}` : ch.label;
    lines.push(`$var wire 1 ${vcdSymbol(ch.bit)} ${name} $end`);
  }
  lines.push('$upscope $end', '$enddefinitions $end');

  const sorted = events.length > 0 ? events : [{ cyc: 0, mask: currentMask }];
  const startMask = sorted[0].mask;
  lines.push('$dumpvars');
  for (const ch of CHANNEL_DEFS) {
    lines.push(`${(startMask >> ch.bit) & 1}${vcdSymbol(ch.bit)}`);
  }
  lines.push('$end');

  let prevMask = startMask;
  for (let i = 1; i < sorted.length; i++) {
    const ev = sorted[i];
    const diff = ev.mask ^ prevMask;
    if (diff === 0) continue;
    lines.push(`#${Math.round(ev.cyc * 62.5)}`);
    for (const ch of CHANNEL_DEFS) {
      if ((diff >> ch.bit) & 1) {
        lines.push(`${(ev.mask >> ch.bit) & 1}${vcdSymbol(ch.bit)}`);
      }
    }
    prevMask = ev.mask;
  }
  const endNs = Math.round(endCycles * 62.5);
  if (endNs > Math.round(sorted[sorted.length - 1].cyc * 62.5)) {
    lines.push(`#${endNs}`);
  }
  return lines.join('\n') + '\n';
}

function buildWavePath(
  events: LogicEvent[],
  bit: number,
  tStart: number,
  tEnd: number,
  currentMask: number,
  width: number,
): string {
  const span = Math.max(1, tEnd - tStart);
  const toX = (cyc: number) => Math.max(0, Math.min(width, ((cyc - tStart) / span) * width));
  const yHi = 4;
  const yLo = 17;

  let curVal = (currentMask >> bit) & 1;
  // Cari nilai awal tepat sebelum/di tStart
  for (let i = 0; i < events.length; i++) {
    if (events[i].cyc <= tStart) {
      curVal = (events[i].mask >> bit) & 1;
    } else {
      break;
    }
  }
  if (events.length > 0 && events[0].cyc > tStart) {
    curVal = (events[0].mask >> bit) & 1;
  }

  let d = `M 0 ${curVal ? yHi : yLo}`;
  for (let i = 0; i < events.length; i++) {
    const ev = events[i];
    if (ev.cyc <= tStart || ev.cyc > tEnd) continue;
    const nextVal = (ev.mask >> bit) & 1;
    if (nextVal !== curVal) {
      const x = toX(ev.cyc).toFixed(1);
      d += ` H ${x} V ${nextVal ? yHi : yLo}`;
      curVal = nextVal;
    }
  }
  d += ` H ${width}`;
  return d;
}

export const SignalsPanel: React.FC<SignalsPanelProps> = ({
  events,
  proto,
  currentMask,
  cycles,
  running,
  frozen,
  onToggleFreeze,
  onClear,
}) => {
  const [group, setGroup] = useState<ChannelGroup>('active');
  const [windowMs, setWindowMs] = useState<number>(200);
  const [busFilter, setBusFilter] = useState<BusFilter>('all');

  const toggledBits = useMemo(() => {
    let bits = currentMask;
    if (events.length > 0) {
      const base = events[0].mask;
      for (const ev of events) {
        bits |= ev.mask ^ base;
      }
    }
    return bits;
  }, [events, currentMask]);

  const channels = useMemo(() => {
    if (group === 'd0_7') return CHANNEL_DEFS.slice(0, 8);
    if (group === 'd8_13') return CHANNEL_DEFS.slice(8, 14);
    if (group === 'a0_5') return CHANNEL_DEFS.slice(14, 20);
    if (group === 'all') return CHANNEL_DEFS;
    const active = CHANNEL_DEFS.filter((c) => ((toggledBits >> c.bit) & 1) !== 0);
    return active.length > 0 ? active : [CHANNEL_DEFS[13], CHANNEL_DEFS[18], CHANNEL_DEFS[19]];
  }, [group, toggledBits]);

  const tEnd = Math.max(cycles, events.length > 0 ? events[events.length - 1].cyc : 0);
  const tStart = windowMs <= 0 ? 0 : Math.max(0, tEnd - windowMs * 16_000);
  const filteredProto = useMemo(() => {
    const list = busFilter === 'all' ? proto : proto.filter((p) => p.bus === busFilter);
    return list.slice(-40).reverse();
  }, [proto, busFilter]);

  function handleExportVcd() {
    const vcd = buildVcd(events, currentMask, tEnd);
    const blob = new Blob([vcd], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `iotbox-signals-${Math.round(tEnd / 16_000)}ms.vcd`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  return (
    <div className="signals-panel">
      <div className="signals-toolbar">
        <div className="signals-group-row">
          <select
            className="signals-select"
            aria-label="Filter kanal logika"
            value={group}
            onChange={(e) => setGroup(e.target.value as ChannelGroup)}
          >
            <option value="active">Kanal aktif</option>
            <option value="d0_7">D0–D7</option>
            <option value="d8_13">D8–D13 (SPI)</option>
            <option value="a0_5">A0–A5 (I²C)</option>
            <option value="all">Semua (20)</option>
          </select>
          <select
            className="signals-select"
            aria-label="Jendela waktu sinyal"
            value={String(windowMs)}
            onChange={(e) => setWindowMs(Number(e.target.value))}
          >
            <option value="10">10 ms</option>
            <option value="50">50 ms</option>
            <option value="200">200 ms</option>
            <option value="1000">1 s</option>
            <option value="0">Semua</option>
          </select>
        </div>
        <div className="signals-group-row">
          <button
            type="button"
            className="mini-btn icon-inline"
            disabled={!running && events.length === 0}
            onClick={onToggleFreeze}
            title={frozen ? 'Lanjutkan perekaman' : 'Bekukan tampilan'}
          >
            {frozen ? <PlayIcon size={12} /> : <PauseIcon size={12} />}
            <span>{frozen ? 'Lanjut' : 'Pause'}</span>
          </button>
          <button type="button" className="mini-btn" onClick={onClear} disabled={events.length === 0 && proto.length === 0}>
            Hapus
          </button>
          <button
            type="button"
            className="mini-btn icon-inline"
            onClick={handleExportVcd}
            title="Ekspor trace ke file .vcd (PulseView / GTKWave)"
          >
            <DownloadIcon size={12} />
            <span>.vcd</span>
          </button>
        </div>
      </div>

      <div className="signals-meta mono-num">
        <span>
          {(tStart / 16_000).toFixed(1)} ms – {(tEnd / 16_000).toFixed(1)} ms
        </span>
        <span>{events.length} tepi · {proto.length} paket</span>
      </div>

      {!running && events.length === 0 ? (
        <p className="empty-hint">
          Klik <strong>Jalankan</strong> atau <strong>Debug</strong> untuk merekam sinyal digital dan paket I²C/SPI/UART.
        </p>
      ) : (
        <div className="wave-list">
          {channels.map((ch) => {
            const highNow = ((currentMask >> ch.bit) & 1) !== 0;
            const path = buildWavePath(events, ch.bit, tStart, tEnd, currentMask, 260);
            return (
              <div key={ch.label} className="wave-row">
                <div className="wave-label">
                  <span className="mono-num">{ch.label}</span>
                  {ch.alias && <span className="wave-alias">{ch.alias}</span>}
                  <span className={`wave-state ${highNow ? 'is-high' : ''}`}>{highNow ? '1' : '0'}</span>
                </div>
                <svg className="wave-svg" viewBox="0 0 260 22" preserveAspectRatio="none" aria-label={`Gelombang ${ch.label}`}>
                  <line x1="0" y1="17" x2="260" y2="17" className="wave-grid-line" />
                  <path d={path} className={`wave-path ${highNow ? 'is-high' : ''}`} />
                </svg>
              </div>
            );
          })}
        </div>
      )}

      <div className="proto-section">
        <div className="proto-head">
          <span className="proto-title">Decoder Protokol</span>
          <div className="proto-filters">
            {(['all', 'I2C', 'SPI', 'UART'] as BusFilter[]).map((b) => (
              <button
                key={b}
                type="button"
                className={`proto-chip ${busFilter === b ? 'is-active' : ''}`}
                onClick={() => setBusFilter(b)}
              >
                {b === 'all' ? 'Semua' : b}
              </button>
            ))}
          </div>
        </div>
        {filteredProto.length === 0 ? (
          <p className="empty-hint">Belum ada transaksi {busFilter === 'all' ? 'I²C/SPI/UART' : busFilter} yang tertangkap.</p>
        ) : (
          <div className="proto-log">
            {filteredProto.map((ev, idx) => (
              <div key={`${ev.cyc}-${idx}`} className="proto-item mono-num">
                <span className="proto-time">{(ev.cyc / 16_000).toFixed(2)}ms</span>
                <span className={`proto-badge is-${ev.bus.toLowerCase()}`}>{ev.bus}</span>
                <span className="proto-msg">{ev.summary}</span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
