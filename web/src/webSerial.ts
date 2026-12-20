// Web Serial API types (opsional di TS lib DOM standar)
interface SerialOpenOptions {
  baudRate: number;
  dataBits?: 7 | 8;
  stopBits?: 1 | 2;
  parity?: 'none' | 'even' | 'odd';
  bufferSize?: number;
}

interface SerialSignals {
  dataTerminalReady?: boolean;
  requestToSend?: boolean;
  break?: boolean;
}

interface WebSerialPort {
  readable: ReadableStream<Uint8Array> | null;
  writable: WritableStream<Uint8Array> | null;
  open(options: SerialOpenOptions): Promise<void>;
  close(): Promise<void>;
  setSignals(signals: SerialSignals): Promise<void>;
}

interface NavigatorWithSerial extends Navigator {
  serial?: {
    requestPort(): Promise<WebSerialPort>;
  };
}

export function isWebSerialSupported(): boolean {
  return typeof navigator !== 'undefined' && typeof (navigator as NavigatorWithSerial).serial?.requestPort === 'function';
}

export interface ParsedHexImage {
  data: Uint8Array;
  minAddr: number;
  maxAddr: number;
  byteCount: number;
}

/** Parse & validasi checksum berkas Intel HEX menjadi citra byte flash linear. */
export function parseIntelHex(hexText: string): ParsedHexImage {
  const lines = hexText.split(/\r?\n/);
  const bytes = new Map<number, number>();
  let upperBase = 0;
  let sawEof = false;
  let minAddr = Number.MAX_SAFE_INTEGER;
  let maxAddr = 0;

  for (let idx = 0; idx < lines.length; idx++) {
    const line = lines[idx].trim();
    if (!line) continue;
    if (!line.startsWith(':')) {
      throw new Error(`Baris ${idx + 1} bukan format Intel HEX (tidak diawali ':').`);
    }
    const rawHex = line.slice(1);
    if (rawHex.length < 10 || rawHex.length % 2 !== 0 || !/^[0-9a-fA-F]+$/.test(rawHex)) {
      throw new Error(`Baris ${idx + 1} Intel HEX tidak valid.`);
    }
    const count = parseInt(rawHex.slice(0, 2), 16);
    const addr = parseInt(rawHex.slice(2, 6), 16);
    const rectype = parseInt(rawHex.slice(6, 8), 16);
    if (rawHex.length !== (count + 5) * 2) {
      throw new Error(`Panjang baris ${idx + 1} Intel HEX tidak sesuai.`);
    }
    let sum = 0;
    for (let i = 0; i < rawHex.length; i += 2) {
      sum = (sum + parseInt(rawHex.slice(i, i + 2), 16)) & 0xff;
    }
    if (sum !== 0) {
      throw new Error(`Checksum baris ${idx + 1} Intel HEX tidak cocok.`);
    }

    if (rectype === 0x00) {
      for (let i = 0; i < count; i++) {
        const b = parseInt(rawHex.slice(8 + i * 2, 10 + i * 2), 16);
        const fullAddr = upperBase + addr + i;
        bytes.set(fullAddr, b);
        if (fullAddr < minAddr) minAddr = fullAddr;
        if (fullAddr > maxAddr) maxAddr = fullAddr;
      }
    } else if (rectype === 0x01) {
      sawEof = true;
      break;
    } else if (rectype === 0x02 && count === 2) {
      upperBase = parseInt(rawHex.slice(8, 12), 16) << 4;
    } else if (rectype === 0x04 && count === 2) {
      upperBase = parseInt(rawHex.slice(8, 12), 16) << 16;
    }
  }

  if (!sawEof || bytes.size === 0) {
    throw new Error('Berkas .hex kosong atau tidak memiliki penutup EOF (:00000001FF).');
  }
  if (maxAddr >= 262_144) {
    throw new Error('Ukuran citra .hex melebihi kapasitas flash AVR (256 KB).');
  }

  const len = maxAddr + 1;
  const data = new Uint8Array(len);
  data.fill(0xff);
  for (const [a, v] of bytes) {
    data[a] = v;
  }
  return { data, minAddr, maxAddr, byteCount: bytes.size };
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function readExact(
  reader: ReadableStreamDefaultReader<Uint8Array>,
  buffer: number[],
  count: number,
  timeoutMs: number,
): Promise<Uint8Array> {
  const deadline = Date.now() + timeoutMs;
  while (buffer.length < count) {
    const remaining = deadline - Date.now();
    if (remaining <= 0) {
      throw new Error('Timeout menunggu balasan bootloader USB.');
    }
    let timer: ReturnType<typeof setTimeout> | null = null;
    const res = await Promise.race([
      reader.read(),
      new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new Error('Timeout membaca port serial USB.')), remaining);
      }),
    ]);
    if (timer) clearTimeout(timer);
    if (res.done) {
      throw new Error('Koneksi USB terputus saat proses flashing.');
    }
    if (res.value) {
      for (const b of res.value) buffer.push(b);
    }
  }
  return Uint8Array.from(buffer.splice(0, count));
}

async function drainReadable(
  reader: ReadableStreamDefaultReader<Uint8Array>,
  buffer: number[],
  ms: number,
): Promise<void> {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    try {
      await readExact(reader, buffer, 1, Math.max(15, end - Date.now()));
    } catch {
      break;
    }
  }
  buffer.length = 0;
}

/** Flash Intel HEX ke Arduino Uno/Nano (Optiboot STK500v1) lewat Web Serial API. */
export async function flashAvrStk500v1(
  hexText: string,
  board: string,
  baudRate: number,
  onProgress: (pct: number, status: string) => void,
): Promise<void> {
  if (!isWebSerialSupported()) {
    throw new Error('Browser ini belum mendukung Web Serial API. Gunakan Chrome, Edge, atau Chromium desktop melalui HTTPS.');
  }
  if (board === 'arduino:avr:mega') {
    throw new Error('Flash USB langsung untuk Arduino Mega (STK500v2) belum didukung. Gunakan Arduino Uno atau Nano (STK500v1).');
  }

  const image = parseIntelHex(hexText);
  if (image.data.length > 32_768) {
    throw new Error(`Ukuran firmware (${image.byteCount} B) melebihi flash ATmega328P (32 KB).`);
  }

  const nav = navigator as NavigatorWithSerial;
  onProgress(5, 'Pilih port USB Arduino...');
  const port = await nav.serial!.requestPort();

  await port.open({ baudRate });
  const writer = port.writable?.getWriter();
  const reader = port.readable?.getReader();
  const rxBuf: number[] = [];

  try {
    if (!writer || !reader) {
      throw new Error('Port serial tidak menyediakan aliran baca/tulis.');
    }

    onProgress(12, 'Mereset papan ke mode bootloader...');
    await port.setSignals({ dataTerminalReady: false, requestToSend: false });
    await delay(120);
    await port.setSignals({ dataTerminalReady: true, requestToSend: true });
    await delay(250);
    await drainReadable(reader, rxBuf, 100);

    onProgress(20, 'Menyinkronkan protokol STK500v1...');
    let synced = false;
    for (let attempt = 0; attempt < 8; attempt++) {
      await writer.write(new Uint8Array([0x30, 0x20])); // GET_SYNC + CRC_EOP
      try {
        const resp = await readExact(reader, rxBuf, 2, 350);
        if (resp[0] === 0x14 && resp[1] === 0x10) {
          synced = true;
          break;
        }
      } catch {
        // Coba ulang sinkronisasi bootloader
      }
      rxBuf.length = 0;
      await delay(80);
    }
    if (!synced) {
      throw new Error(
        `Gagal sinkron dengan bootloader pada ${baudRate} baud. Periksa kabel USB, tutup Serial Monitor lain, atau coba 57600 baud untuk Nano lama.`,
      );
    }

    const sendCmd = async (payload: number[], label: string) => {
      await writer.write(Uint8Array.from(payload));
      const resp = await readExact(reader, rxBuf, 2, 2000);
      if (resp[0] !== 0x14 || resp[1] !== 0x10) {
        throw new Error(`Bootloader menolak perintah ${label} (0x${resp[0].toString(16)} 0x${resp[1].toString(16)}).`);
      }
    };

    onProgress(28, 'Masuk mode pemrograman...');
    await sendCmd([0x50, 0x20], 'ENTER_PROGMODE'); // Cmnd_STK_ENTER_PROGMODE

    const pageSize = 128; // ATmega328P flash page size
    const totalPages = Math.ceil(image.data.length / pageSize);
    for (let p = 0; p < totalPages; p++) {
      const byteAddr = p * pageSize;
      const wordAddr = byteAddr >> 1;
      await sendCmd([0x55, wordAddr & 0xff, (wordAddr >> 8) & 0xff, 0x20], 'LOAD_ADDRESS');

      const chunk = new Uint8Array(pageSize);
      chunk.fill(0xff);
      chunk.set(image.data.subarray(byteAddr, Math.min(image.data.length, byteAddr + pageSize)));

      const cmd = new Uint8Array(5 + pageSize);
      cmd[0] = 0x64; // Cmnd_STK_PROG_PAGE
      cmd[1] = 0x00;
      cmd[2] = pageSize;
      cmd[3] = 0x46; // 'F' = Flash
      cmd.set(chunk, 4);
      cmd[4 + pageSize] = 0x20; // CRC_EOP
      await writer.write(cmd);

      const resp = await readExact(reader, rxBuf, 2, 3000);
      if (resp[0] !== 0x14 || resp[1] !== 0x10) {
        throw new Error(`Gagal menulis halaman flash #${p + 1}.`);
      }
      const pct = 30 + Math.round(((p + 1) / totalPages) * 65);
      onProgress(pct, `Menulis flash ${p + 1}/${totalPages} (${image.byteCount} byte)...`);
    }

    await sendCmd([0x51, 0x20], 'LEAVE_PROGMODE');
    onProgress(100, `Flash selesai (${image.byteCount} byte ke ${board}).`);
  } finally {
    try {
      await reader?.cancel();
    } catch {
      // Abaikan
    }
    try {
      reader?.releaseLock();
    } catch {
      // Abaikan
    }
    try {
      writer?.releaseLock();
    } catch {
      // Abaikan
    }
    try {
      await port.close();
    } catch {
      // Abaikan
    }
  }
}

export interface PhysicalSerialSession {
  write: (text: string) => Promise<void>;
  close: () => Promise<void>;
}

/** Buka sesi Serial Monitor dua arah ke board fisik melalui Web Serial API. */
export async function openPhysicalSerial(
  baudRate: number,
  onChunk: (text: string) => void,
  onDisconnect: (reason?: string) => void,
): Promise<PhysicalSerialSession> {
  if (!isWebSerialSupported()) {
    throw new Error('Browser ini belum mendukung Web Serial API. Gunakan Chrome atau Edge desktop melalui HTTPS.');
  }

  const nav = navigator as NavigatorWithSerial;
  const port = await nav.serial!.requestPort();
  await port.open({ baudRate });

  const decoder = new TextDecoder();
  const encoder = new TextEncoder();
  const reader = port.readable?.getReader();
  const writer = port.writable?.getWriter();
  let closed = false;

  const readLoop = (async () => {
    if (!reader) return;
    try {
      while (!closed) {
        const { value, done } = await reader.read();
        if (done) break;
        if (value) {
          onChunk(decoder.decode(value, { stream: true }));
        }
      }
      if (!closed) onDisconnect('Perangkat USB terputus.');
    } catch (err) {
      if (!closed) {
        onDisconnect(err instanceof Error ? err.message : 'Koneksi USB terputus.');
      }
    }
  })();

  return {
    async write(text: string) {
      if (!writer || closed) return;
      await writer.write(encoder.encode(text));
    },
    async close() {
      if (closed) return;
      closed = true;
      try {
        await reader?.cancel();
      } catch {
        // Abaikan
      }
      await readLoop.catch(() => {});
      try {
        reader?.releaseLock();
      } catch {
        // Abaikan
      }
      try {
        writer?.releaseLock();
      } catch {
        // Abaikan
      }
      try {
        await port.close();
      } catch {
        // Abaikan
      }
    },
  };
}
