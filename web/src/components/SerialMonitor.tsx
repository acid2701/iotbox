import React, { useEffect, useRef, useState } from 'react';
import { SendIcon, TrashIcon, UsbIcon } from './Icons';

interface Props {
  output: string;
  running: boolean;
  baudRate: number;
  onClear: () => void;
  onSend: (text: string) => void;
  usbSupported: boolean;
  usbConnected: boolean;
  usbBusy: boolean;
  usbBaud: number;
  usbOutput: string;
  onChangeUsbBaud: (baud: number) => void;
  onConnectUsb: () => void;
  onDisconnectUsb: () => void;
  onClearUsb: () => void;
  onSendUsb: (text: string) => void;
  onOpenFlashModal: () => void;
}

export const SerialMonitor: React.FC<Props> = ({
  output,
  running,
  baudRate,
  onClear,
  onSend,
  usbSupported,
  usbConnected,
  usbBusy,
  usbBaud,
  usbOutput,
  onChangeUsbBaud,
  onConnectUsb,
  onDisconnectUsb,
  onClearUsb,
  onSendUsb,
  onOpenFlashModal,
}) => {
  const [source, setSource] = useState<'sim' | 'usb'>('sim');
  const [input, setInput] = useState('');
  const [lineEnding, setLineEnding] = useState<'lf' | 'crlf' | 'none'>('lf');
  const [autoScroll, setAutoScroll] = useState(true);
  const preRef = useRef<HTMLPreElement | null>(null);

  const isUsb = source === 'usb';
  const activeOutput = isUsb ? usbOutput : output;
  const canSend = isUsb ? usbConnected : running;

  useEffect(() => {
    if (!autoScroll || !preRef.current) return;
    preRef.current.scrollTop = preRef.current.scrollHeight;
  }, [activeOutput, autoScroll]);

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!canSend || !input) return;
    const suffix = lineEnding === 'lf' ? '\n' : lineEnding === 'crlf' ? '\r\n' : '';
    if (isUsb) {
      onSendUsb(`${input}${suffix}`);
    } else {
      onSend(`${input}${suffix}`);
    }
    setInput('');
  }

  return (
    <div className="serial-pane">
      <div className="serial-toolbar">
        <div className="serial-meta">
          <div className="serial-source-switch" role="group" aria-label="Sumber Serial">
            <button
              type="button"
              className={`proto-chip ${!isUsb ? 'is-active' : ''}`}
              aria-pressed={!isUsb}
              onClick={() => setSource('sim')}
            >
              Simulasi
            </button>
            <button
              type="button"
              className={`proto-chip ${isUsb ? 'is-active' : ''}`}
              aria-pressed={isUsb}
              onClick={() => setSource('usb')}
            >
              USB
            </button>
          </div>
          <span className={`sim-dot ${canSend ? 'is-running' : ''}`} aria-hidden="true" />
          <span className="serial-status-txt">{canSend ? 'Aktif' : 'Siap'}</span>
          {!isUsb ? (
            <span className="comp-badge">{baudRate} baud</span>
          ) : (
            <select
              aria-label="Baud rate USB Serial"
              className="signals-select"
              disabled={usbConnected || usbBusy}
              value={String(usbBaud)}
              onChange={(e) => onChangeUsbBaud(Number(e.target.value))}
            >
              <option value="9600">9600</option>
              <option value="57600">57600</option>
              <option value="115200">115200</option>
            </select>
          )}
        </div>
        <div className="serial-tools">
          {isUsb && (
            <>
              <button
                type="button"
                className="mini-btn icon-inline"
                disabled={!usbSupported || usbBusy}
                onClick={usbConnected ? onDisconnectUsb : onConnectUsb}
              >
                <UsbIcon size={12} />
                <span>{usbConnected ? 'Putus' : usbBusy ? 'Menyambung...' : 'Hubungkan'}</span>
              </button>
              <button
                type="button"
                className="mini-btn"
                onClick={onOpenFlashModal}
                title="Flash .hex ke Arduino lewat USB"
              >
                Flash
              </button>
            </>
          )}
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
            onClick={isUsb ? onClearUsb : onClear}
          >
            <TrashIcon size={13} />
            <span>Bersihkan</span>
          </button>
        </div>
      </div>

      {isUsb && !usbSupported && (
        <div className="status-banner is-warn" role="status">
          <span>Web Serial API belum didukung di browser ini. Gunakan Chrome, Edge, atau Chromium desktop melalui HTTPS.</span>
        </div>
      )}

      <pre ref={preRef} className="serial-console" aria-live="polite">
        {activeOutput ||
          (isUsb
            ? usbConnected
              ? 'Terhubung ke board USB. Menunggu data serial fisik...'
              : 'Hubungkan Arduino lewat kabel USB lalu tekan Hubungkan untuk Serial Monitor fisik.'
            : 'Output Serial.print(...) akan muncul di sini saat simulasi berjalan.')}
      </pre>

      <form className="serial-send-row" onSubmit={handleSubmit}>
        <input
          type="text"
          className="text-input serial-input"
          placeholder={
            canSend
              ? isUsb
                ? 'Kirim data ke board USB...'
                : 'Kirim data ke Serial.read()...'
              : isUsb
                ? 'Hubungkan USB untuk mengirim data...'
                : 'Jalankan simulasi untuk kirim Serial...'
          }
          aria-label="Input Serial RX"
          disabled={!canSend}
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
          disabled={!canSend || !input}
          aria-label="Kirim ke Serial"
        >
          <SendIcon size={14} />
          <span>Kirim</span>
        </button>
      </form>
    </div>
  );
};
