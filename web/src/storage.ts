import { KanvasProject } from './types';

const DB_NAME = 'kanvas_workspace_db';
const DB_VERSION = 1;
const STORE_PROJECTS = 'projects';
const STORE_META = 'meta';
const META_LAST_PROJECT = 'last_project_id';
const EDIT_TOKEN_PREFIX = 'kanvas_edit_token_';

export const STARTER_SKETCH = `// Blink LED pada Pin 13 (Arduino UNO)
void setup() {
  pinMode(13, OUTPUT);
  Serial.begin(9600);
  Serial.println("Simulator IoT siap!");
}

void loop() {
  digitalWrite(13, HIGH);
  Serial.println("LED: ON");
  delay(500);
  digitalWrite(13, LOW);
  Serial.println("LED: OFF");
  delay(500);
}
`;

export function createId(prefix = 'proj'): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return `${prefix}_${crypto.randomUUID().slice(0, 8)}`;
  }
  return `${prefix}_${Math.random().toString(36).slice(2, 10)}`;
}

export function createStarterProject(title = 'Blink LED Arduino UNO'): KanvasProject {
  return {
    schemaVersion: 1,
    id: createId('proj'),
    title,
    board: 'arduino:avr:uno',
    sketch: STARTER_SKETCH,
    libraries: [],
    circuit: {
      viewport: { x: 40, y: 24, zoom: 0.85 },
      components: [
        {
          uid: 'uno-1',
          typeId: 'UNO',
          x: 120,
          y: 260,
          rotation: 0,
          props: {},
        },
        {
          uid: 'res-1',
          typeId: 'RESISTOR',
          x: 344,
          y: 126,
          rotation: 0,
          props: { resistance: '220' },
        },
        {
          uid: 'led-1',
          typeId: 'LED',
          x: 246,
          y: 84,
          rotation: 0,
          props: { color: '#ef4444' },
        },
      ],
      wires: [
        {
          id: 'w-1',
          from: { uid: 'uno-1', pin: 'H1_4' },
          to: { uid: 'res-1', pin: '2' },
          color: '#ef4444',
          waypoints: [],
        },
        {
          id: 'w-2',
          from: { uid: 'res-1', pin: '1' },
          to: { uid: 'led-1', pin: 'A' },
          color: '#f59e0b',
          waypoints: [],
        },
        {
          id: 'w-3',
          from: { uid: 'led-1', pin: 'K' },
          to: { uid: 'uno-1', pin: 'H1_3' },
          color: '#1e293b',
          waypoints: [],
        },
      ],
    },
    updatedAt: new Date().toISOString(),
  };
}

export function createBlankProject(title = 'Proyek Baru'): KanvasProject {
  return {
    schemaVersion: 1,
    id: createId('proj'),
    title,
    board: 'arduino:avr:uno',
    sketch: `void setup() {\n}\n\nvoid loop() {\n}\n`,
    libraries: [],
    circuit: {
      viewport: { x: 40, y: 24, zoom: 0.85 },
      components: [],
      wires: [],
    },
    updatedAt: new Date().toISOString(),
  };
}

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === 'undefined') {
      reject(new Error('IndexedDB tidak tersedia'));
      return;
    }
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE_PROJECTS)) {
        db.createObjectStore(STORE_PROJECTS, { keyPath: 'id' });
      }
      if (!db.objectStoreNames.contains(STORE_META)) {
        db.createObjectStore(STORE_META);
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error('Gagal membuka IndexedDB'));
  });
}

export async function listLocalProjects(): Promise<KanvasProject[]> {
  try {
    const db = await openDb();
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_PROJECTS, 'readonly');
      const req = tx.objectStore(STORE_PROJECTS).getAll();
      req.onsuccess = () => {
        const list = (req.result as KanvasProject[]) ?? [];
        list.sort((a, b) => (b.updatedAt || '').localeCompare(a.updatedAt || ''));
        resolve(list);
      };
      req.onerror = () => reject(req.error);
    });
  } catch {
    return [];
  }
}

export async function saveLocalProject(project: KanvasProject): Promise<void> {
  const updated: KanvasProject = {
    ...project,
    updatedAt: new Date().toISOString(),
  };
  try {
    const db = await openDb();
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction([STORE_PROJECTS, STORE_META], 'readwrite');
      tx.objectStore(STORE_PROJECTS).put(updated);
      tx.objectStore(STORE_META).put(updated.id, META_LAST_PROJECT);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
  } catch {
    // Abaikan jika private browsing memblokir IndexedDB
  }
}

export async function deleteLocalProject(id: string): Promise<void> {
  try {
    const db = await openDb();
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(STORE_PROJECTS, 'readwrite');
      tx.objectStore(STORE_PROJECTS).delete(id);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
  } catch {
    // Abaikan
  }
}

export async function getLastProjectId(): Promise<string | null> {
  try {
    const db = await openDb();
    return await new Promise((resolve) => {
      const tx = db.transaction(STORE_META, 'readonly');
      const req = tx.objectStore(STORE_META).get(META_LAST_PROJECT);
      req.onsuccess = () => resolve((req.result as string) ?? null);
      req.onerror = () => resolve(null);
    });
  } catch {
    return null;
  }
}

export function getEditToken(slug: string): string | null {
  try {
    return localStorage.getItem(`${EDIT_TOKEN_PREFIX}${slug}`);
  } catch {
    return null;
  }
}

export function saveEditToken(slug: string, token: string): void {
  try {
    localStorage.setItem(`${EDIT_TOKEN_PREFIX}${slug}`, token);
  } catch {
    // Abaikan
  }
}

export function downloadProjectFile(project: KanvasProject): void {
  const safeName =
    project.title
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-|-$/g, '') || 'proyek-iot';
  const blob = new Blob([JSON.stringify(project, null, 2)], {
    type: 'application/json',
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `${safeName}.kanvas.json`;
  a.click();
  URL.revokeObjectURL(url);
}

export function parseProjectFile(raw: string): KanvasProject {
  const data = JSON.parse(raw) as Partial<KanvasProject>;
  if (
    !data ||
    data.schemaVersion !== 1 ||
    typeof data.title !== 'string' ||
    typeof data.sketch !== 'string' ||
    !data.circuit ||
    !Array.isArray(data.circuit.components) ||
    !Array.isArray(data.circuit.wires)
  ) {
    throw new Error('Format berkas .kanvas.json tidak valid.');
  }
  const allowedBoards: KanvasProject['board'][] = [
    'arduino:avr:uno',
    'arduino:avr:nano',
    'arduino:avr:mega',
    'esp8266:esp8266:nodemcuv2',
    'esp8266:esp8266:d1_mini',
    'esp32:esp32:esp32',
    'esp32:esp32:esp32cam',
    'rp2040:rp2040:rpipico',
    'STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8',
  ];
  const board = allowedBoards.includes(data.board as KanvasProject['board'])
    ? (data.board as KanvasProject['board'])
    : 'arduino:avr:uno';
  return {
    schemaVersion: 1,
    id: createId('proj'),
    title: data.title.trim().slice(0, 100) || 'Proyek Impor',
    board,
    sketch: data.sketch,
    libraries: Array.isArray(data.libraries) ? data.libraries : [],
    circuit: {
      viewport: data.circuit.viewport ?? { x: 40, y: 24, zoom: 0.85 },
      components: data.circuit.components,
      wires: data.circuit.wires,
    },
    updatedAt: new Date().toISOString(),
  };
}
