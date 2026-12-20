import React, { useEffect, useRef, useState } from 'react';
import { SendIcon, TrashIcon } from './Icons';

interface Props {
  output: string;
  running: boolean;
  baudRate: number;
  onClear: () => void;
  onSend: (text: string) => void;
}

export const SerialMonitor: React.FC<Props> = ({
  output,
  running,
  baudRate,
  onClear,
  onSend,
}) => {
  const [input, setInput] = useState('');
  const [lineEnding, setLineEnding] = useState<'lf' | 'crlf' | 'none'>('lf');
  const [autoScroll, setAutoScroll] = useState(true);
  const preRef = useRef<HTMLPreElement | null>(null);

  useEffect(() => {
    if (!autoScroll || !preRef.current) return;
    preRef.current.scrollTop = preRef.current.scrollHeight;
  }, [output, autoScroll]);

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!running || !input) return;
    const suffix = lineEnding === 'lf' ? '\n' : lineEnding === 'crlf' ? '\r\n' : '';
    onSend(`${input}${suffix}`);
    setInput('');
  }

  return (
    <div className="serial-pane">
      <div className="serial-toolbar">
        <div className="serial-meta">
          <span className={`sim-dot ${running ? 'is-running' : ''}`} aria-hidden="true" />
          <span className="serial-status-txt">{running ? 'Aktif' : 'Siap'}</span>
          <span className="comp-badge">{baudRate} baud</span>
        </div>
        <div className="serial-tools">
          <button
            type="button"
            className={`mini-btn ${autoScroll ? 'is-toggled' : ''}`}
            aria-pressed={autoScroll}
            onClick={() => setAutoScroll((v) => !v)}
          >
            Auto-scroll
          </button>
          <button
            type="button"
            className="mini-btn"
            aria-label="Bersihkan output serial"
            onClick={onClear}
          >
            <TrashIcon size={13} />
            <span>Bersihkan</span>
          </button>
        </div>
      </div>

      <pre ref={preRef} className="serial-console" aria-live="polite">
        {output || 'Output Serial.print(...) akan muncul di sini saat simulasi berjalan.'}
      </pre>

      <form className="serial-send-row" onSubmit={handleSubmit}>
        <input
          type="text"
          className="text-input serial-input"
          placeholder={running ? 'Kirim data ke Serial.read()...' : 'Jalankan simulasi untuk kirim Serial...'}
          aria-label="Input Serial RX"
          disabled={!running}
          value={input}
          onChange={(e) => setInput(e.target.value)}
        />
        <select
          aria-label="Akhiran baris Serial"
          className="board-select"
          value={lineEnding}
          onChange={(e) => setLineEnding(e.target.value as 'lf' | 'crlf' | 'none')}
        >
          <option value="lf">\n (LF)</option>
          <option value="crlf">\r\n (CRLF)</option>
          <option value="none">Tanpa</option>
        </select>
        <button
          type="submit"
          className="btn-secondary serial-send-btn"
          disabled={!running || !input}
          aria-label="Kirim ke Serial"
        >
          <SendIcon size={14} />
          <span>Kirim</span>
        </button>
      </form>
    </div>
  );
};
