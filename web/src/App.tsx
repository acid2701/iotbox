import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  claimGuestProjects,
  compileSketch,
  createSharedProject,
  deleteCloudProject,
  fetchAuthMe,
  fetchCatalog,
  fetchSharedProject,
  listMyCloudProjects,
  logoutAccount,
  updateProjectVisibility,
  updateSharedProject,
} from './api';
import { AdminPage } from './components/AdminPage';
import { AuthModal } from './components/AuthModal';
import { ClassesPage } from './components/ClassesPage';
import { FeedPage } from './components/FeedPage';
import { CircuitCanvas, WIRE_COLORS } from './components/CircuitCanvas';
import { componentBoxSize, ComponentThumb } from './components/ComponentArt';
import { CodeEditor } from './components/CodeEditor';
import { CompilerOutput } from './components/CompilerOutput';
import { DebugPanel } from './components/DebugPanel';
import { insertIncludeInSketch, LibrariesPanel } from './components/LibrariesPanel';
import { SerialMonitor } from './components/SerialMonitor';
import { SignalsPanel } from './components/SignalsPanel';
import initWasm, { SimEngine } from './wasm/sim_core';
import {
  ArchiveZipIcon,
  BookLibraryIcon,
  BrandCircuitIcon,
  BugIcon,
  CanvasBoardIcon,
  CloseIcon,
  CodeBracketsIcon,
  CompileBoltIcon,
  FeedGridIcon,
  FolderIcon,
  GridComponentsIcon,
  MoonIcon,
  PanelLeftIcon,
  PlayIcon,
  PlusIcon,
  RotateCcwIcon,
  SearchIcon,
  ShareIcon,
  StopIcon,
  SunIcon,
  TerminalIcon,
  UserIcon,
  UsersGroupIcon,
  VolumeOffIcon,
  VolumeOnIcon,
  WaveformIcon,
} from './components/Icons';
import {
  ComponentDetailModal,
  ExportModal,
  KeysModal,
  ProjectsModal,
  ShareModal,
} from './components/Modals';
import {
  buildBom,
  exportCircuitPng,
  exportCircuitSvg,
  exportMarkdown,
  exportPdfReport,
  exportProjectZip,
} from './exportUtils';
import {
  flashAvrStk500v1,
  isWebSerialSupported,
  openPhysicalSerial,
  parseIntelHex,
  PhysicalSerialSession,
} from './webSerial';
import { EXAMPLE_TEMPLATES } from './examples';
import {
  createBlankProject,
  createId,
  createStarterProject,
  deleteLocalProject,
  downloadProjectFile,
  getEditToken,
  getLastProjectId,
  listLocalProjects,
  parseProjectFile,
  saveEditToken,
  saveLocalProject,
} from './storage';
import {
  AuthMeResponse,
  CatalogComponent,
  CatalogLibrary,
  CompileResult,
  ComponentCategory,
  DebugState,
  KanvasProject,
  LogicEvent,
  LogicTraceBatch,
  MobileTab,
  PlacedComponent,
  ProjectSummary,
  ProjectVisibility,
  ProtoEvent,
  SimSnapshot,
  ThemeMode,
  Wire,
  WireEndpoint,
} from './types';

interface CircuitSnapshot {
  components: PlacedComponent[];
  wires: Wire[];
}

const MAX_UNDO_STEPS = 50;

function cloneCircuitSnapshot(c: { components: PlacedComponent[]; wires: Wire[] }): CircuitSnapshot {
  return {
    components: c.components.map((item) => ({
      ...item,
      props: { ...item.props },
    })),
    wires: c.wires.map((w) => ({
      ...w,
      from: { ...w.from },
      to: { ...w.to },
      waypoints: w.waypoints.map((p) => ({ ...p })),
    })),
  };
}

let wasmReadyPromise: Promise<unknown> | null = null;
function ensureWasmReady(): Promise<unknown> {
  if (!wasmReadyPromise) {
    wasmReadyPromise = initWasm();
  }
  return wasmReadyPromise;
}

function detectInitialTheme(): ThemeMode {
  try {
    const saved = localStorage.getItem('kanvas_theme');
    if (saved === 'light' || saved === 'dark') return saved;
  } catch {
    // Abaikan
  }
  if (typeof window !== 'undefined' && window.matchMedia?.('(prefers-color-scheme: light)').matches) {
    return 'light';
  }
  return 'dark';
}

function detectSharedSlug(): string | null {
  const m = window.location.pathname.match(/^\/p\/([a-zA-Z0-9_-]+)/);
  return m ? m[1] : null;
}

const CAT_LABELS: Array<{ id: 'all' | ComponentCategory; label: string }> = [
  { id: 'all', label: 'Semua' },
  { id: 'board', label: 'Papan' },
  { id: 'basic', label: 'Dasar' },
  { id: 'output', label: 'Keluaran' },
  { id: 'sensor', label: 'Sensor' },
];

export const App: React.FC = () => {
  const [theme, setTheme] = useState<ThemeMode>(detectInitialTheme);
  const [catalog, setCatalog] = useState<CatalogComponent[]>([]);
  const [libraries, setLibraries] = useState<CatalogLibrary[]>([]);
  const [catalogError, setCatalogError] = useState<string | null>(null);

  const [localProjects, setLocalProjects] = useState<KanvasProject[]>([]);
  const [project, setProject] = useState<KanvasProject>(() => createStarterProject());
  const [sharedSlug, setSharedSlug] = useState<string | null>(detectSharedSlug);
  const [sharedViews, setSharedViews] = useState<number>(0);
  const [lastShareSlug, setLastShareSlug] = useState<string | null>(null);
  const [saveLabel, setSaveLabel] = useState<string>('Tersimpan');

  const [catFilter, setCatFilter] = useState<'all' | ComponentCategory>('all');
  const [searchQ, setSearchQ] = useState('');
  const [wireColor, setWireColor] = useState(WIRE_COLORS[0].hex);

  const [compiling, setCompiling] = useState(false);
  const [compileResult, setCompileResult] = useState<CompileResult | null>(null);
  const [compiledKey, setCompiledKey] = useState<string | null>(null);
  const [outputTab, setOutputTab] = useState<'compiler' | 'serial' | 'signals' | 'debug' | 'libraries'>('compiler');
  const [editorFocusLoc, setEditorFocusLoc] = useState<{ line: number; col?: number; seq: number } | null>(null);
  const [circuitHistory, setCircuitHistory] = useState<{
    past: CircuitSnapshot[];
    future: CircuitSnapshot[];
  }>({ past: [], future: [] });

  const [simRunning, setSimRunning] = useState(false);
  const [simPaused, setSimPaused] = useState(false);
  const [simStarting, setSimStarting] = useState(false);
  const [simState, setSimState] = useState<SimSnapshot | null>(null);
  const [simSpeed, setSimSpeed] = useState<number>(1);
  const [soundMuted, setSoundMuted] = useState<boolean>(false);
  const [serialOutput, setSerialOutput] = useState('');
  const [debugState, setDebugState] = useState<DebugState | null>(null);
  const [prevRegs, setPrevRegs] = useState<number[] | null>(null);
  const [debugEpoch, setDebugEpoch] = useState(0);
  const [breakpoints, setBreakpoints] = useState<number[]>([]);
  const [logicEvents, setLogicEvents] = useState<LogicEvent[]>([]);
  const [protoEvents, setProtoEvents] = useState<ProtoEvent[]>([]);
  const [logicMask, setLogicMask] = useState<number>(0);
  const [logicCycles, setLogicCycles] = useState<number>(0);
  const [traceFrozen, setTraceFrozen] = useState<boolean>(false);

  // Responsive panel states
  const [mobileTab, setMobileTab] = useState<MobileTab>('canvas');
  const [catalogOpen, setCatalogOpen] = useState(true);
  const [selectedExample, setSelectedExample] = useState<string>('');
  const [tabletDrawerOpen, setTabletDrawerOpen] = useState(false);
  const [tabletCodeOpen, setTabletCodeOpen] = useState(false);
  const [projectsOpen, setProjectsOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [keysOpen, setKeysOpen] = useState(false);
  const [customHex, setCustomHex] = useState<{ name: string; hex: string; bytes: number } | null>(null);
  const [usbConnected, setUsbConnected] = useState(false);
  const [usbBusy, setUsbBusy] = useState(false);
  const [usbBaud, setUsbBaud] = useState(9600);
  const [usbOutput, setUsbOutput] = useState('');
  const [flashBaud, setFlashBaud] = useState(115200);
  const [flashing, setFlashing] = useState(false);
  const [flashProgress, setFlashProgress] = useState(0);
  const [flashStatus, setFlashStatus] = useState<string | null>(null);
  const [flashError, setFlashError] = useState<string | null>(null);
  const [detailComp, setDetailComp] = useState<CatalogComponent | null>(null);
  const [shareOpen, setShareOpen] = useState(false);
  const [shareBusy, setShareBusy] = useState(false);
  const [shareError, setShareError] = useState<string | null>(null);
  const [shareVisibility, setShareVisibility] = useState<ProjectVisibility>('unlisted');
  const [sharedBannerHidden, setSharedBannerHidden] = useState(false);
  const [routePath, setRoutePath] = useState<string>(() => window.location.pathname);
  const [auth, setAuth] = useState<AuthMeResponse | null>(null);
  const [authOpen, setAuthOpen] = useState(false);
  const [authBusy, setAuthBusy] = useState(false);
  const [authError, setAuthError] = useState<string | null>(null);
  const [announcementHidden, setAnnouncementHidden] = useState(false);
  const [cloudAccountProjects, setCloudAccountProjects] = useState<ProjectSummary[]>([]);
  const [cloudGuestProjects, setCloudGuestProjects] = useState<ProjectSummary[]>([]);
  const [cloudLoading, setCloudLoading] = useState(false);
  const [cloudError, setCloudError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  useEffect(() => {
    setSharedBannerHidden(false);
  }, [sharedSlug]);

  const saveTimerRef = useRef<number | null>(null);
  const initializedRef = useRef(false);
  const engineRef = useRef<SimEngine | null>(null);
  const rafRef = useRef<number | null>(null);
  const simSpeedRef = useRef<number>(1);
  simSpeedRef.current = simSpeed;
  const simPausedRef = useRef<boolean>(false);
  simPausedRef.current = simPaused;
  const traceFrozenRef = useRef<boolean>(false);
  traceFrozenRef.current = traceFrozen;
  const breakpointsRef = useRef<number[]>([]);
  breakpointsRef.current = breakpoints;
  const logicEventsRef = useRef<LogicEvent[]>([]);
  const protoEventsRef = useRef<ProtoEvent[]>([]);
  const logicMaskRef = useRef<number>(0);
  const logicCyclesRef = useRef<number>(0);
  const lastDebugRegsRef = useRef<number[] | null>(null);
  const usbSessionRef = useRef<PhysicalSerialSession | null>(null);
  const usbSupported = useMemo(() => isWebSerialSupported(), []);
  const bomItems = useMemo(() => buildBom(project, catalog), [project, catalog]);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const oscRef = useRef<OscillatorNode | null>(null);
  const gainRef = useRef<GainNode | null>(null);
  const lastCoalesceRef = useRef<{ key: string; at: number } | null>(null);
  const projectRef = useRef(project);
  projectRef.current = project;
  const historyRef = useRef(circuitHistory);
  historyRef.current = circuitHistory;

  // Sinkronkan audio buzzer (Web Audio API) selama simulasi berjalan
  useEffect(() => {
    const anyBuzzer =
      simRunning &&
      !soundMuted &&
      Object.values(simState?.buzzerActive ?? {}).some(Boolean);
    if (anyBuzzer) {
      try {
        if (!audioCtxRef.current) {
          const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
          if (!Ctx) return;
          audioCtxRef.current = new Ctx();
        }
        const ctx = audioCtxRef.current;
        if (ctx.state === 'suspended') {
          void ctx.resume();
        }
        if (!oscRef.current) {
          const osc = ctx.createOscillator();
          const gain = ctx.createGain();
          osc.type = 'square';
          osc.frequency.value = 1800;
          gain.gain.value = 0.04;
          osc.connect(gain);
          gain.connect(ctx.destination);
          osc.start();
          oscRef.current = osc;
          gainRef.current = gain;
        }
      } catch {
        // Abaikan jika browser memblokir AudioContext
      }
    } else if (oscRef.current) {
      try {
        oscRef.current.stop();
        oscRef.current.disconnect();
        gainRef.current?.disconnect();
      } catch {
        // Abaikan
      }
      oscRef.current = null;
      gainRef.current = null;
    }
  }, [simRunning, simState?.buzzerActive, soundMuted]);

  useEffect(() => {
    return () => {
      try {
        oscRef.current?.stop();
        void audioCtxRef.current?.close();
      } catch {
        // Abaikan
      }
    };
  }, []);

  // Pintasan global: Ctrl+Enter (compile), A (toggle katalog), Space (jalankan/hentikan)
  useEffect(() => {
    const onGlobalKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
        e.preventDefault();
        if (!compiling && !simStarting) void handleCompile();
        return;
      }
      const target = e.target as HTMLElement | null;
      const typing =
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          Boolean(target.closest('.cm-editor')));
      if (typing || projectsOpen || shareOpen || keysOpen || Boolean(detailComp)) return;
      if (e.key === 'a' || e.key === 'A') {
        e.preventDefault();
        if (window.innerWidth >= 1024) setCatalogOpen((v) => !v);
        else if (window.innerWidth >= 640) setTabletDrawerOpen((v) => !v);
        else setMobileTab((t) => (t === 'components' ? 'canvas' : 'components'));
      } else if (e.key === ' ') {
        e.preventDefault();
        if (!compiling && !simStarting) void handleToggleRun();
      }
    };
    window.addEventListener('keydown', onGlobalKey);
    return () => window.removeEventListener('keydown', onGlobalKey);
  });

  async function handleLoadExample(exampleId: string) {
    const tpl = EXAMPLE_TEMPLATES.find((ex) => ex.id === exampleId);
    if (!tpl) return;
    setSelectedExample(exampleId);
    stopSimulation();
    const next = tpl.build();
    await saveLocalProject(next);
    setLocalProjects(await listLocalProjects());
    setProject(next);
    resetHistory();
    setCompileResult(null);
    setCompiledKey(null);
    setSerialOutput('');
    setToast(`Memuat contoh: ${tpl.label}`);
  }

  function resetHistory() {
    lastCoalesceRef.current = null;
    const empty = { past: [], future: [] };
    historyRef.current = empty;
    setCircuitHistory(empty);
  }

  function mutateCircuit(
    updater: (circuit: KanvasProject['circuit']) => KanvasProject['circuit'],
    coalesceKey?: string,
  ) {
    const prev = projectRef.current;
    const nextCircuit = updater(prev.circuit);
    if (coalesceKey !== 'skip') {
      const now = Date.now();
      const prevCoalesce = lastCoalesceRef.current;
      const isCoalesced =
        Boolean(coalesceKey) &&
        prevCoalesce !== null &&
        prevCoalesce.key === coalesceKey &&
        now - prevCoalesce.at < 700;
      if (coalesceKey) {
        lastCoalesceRef.current = { key: coalesceKey, at: now };
      } else {
        lastCoalesceRef.current = null;
      }
      if (!isCoalesced) {
        const snap = cloneCircuitSnapshot(prev.circuit);
        const nextHistory = {
          past: [...historyRef.current.past.slice(-(MAX_UNDO_STEPS - 1)), snap],
          future: [] as CircuitSnapshot[],
        };
        historyRef.current = nextHistory;
        setCircuitHistory(nextHistory);
      }
    }
    const nextProject = { ...prev, circuit: nextCircuit };
    projectRef.current = nextProject;
    setProject(nextProject);
  }

  function handleUndo() {
    if (sharedSlug) return;
    const h = historyRef.current;
    if (h.past.length === 0) return;
    const target = h.past[h.past.length - 1];
    const prev = projectRef.current;
    const currentSnap = cloneCircuitSnapshot(prev.circuit);
    const nextHistory = {
      past: h.past.slice(0, -1),
      future: [currentSnap, ...h.future].slice(0, MAX_UNDO_STEPS),
    };
    const nextProject = {
      ...prev,
      circuit: {
        ...prev.circuit,
        components: target.components,
        wires: target.wires,
      },
    };
    historyRef.current = nextHistory;
    projectRef.current = nextProject;
    setCircuitHistory(nextHistory);
    setProject(nextProject);
  }

  function handleRedo() {
    if (sharedSlug) return;
    const h = historyRef.current;
    if (h.future.length === 0) return;
    const target = h.future[0];
    const prev = projectRef.current;
    const currentSnap = cloneCircuitSnapshot(prev.circuit);
    const nextHistory = {
      past: [...h.past.slice(-(MAX_UNDO_STEPS - 1)), currentSnap],
      future: h.future.slice(1),
    };
    const nextProject = {
      ...prev,
      circuit: {
        ...prev.circuit,
        components: target.components,
        wires: target.wires,
      },
    };
    historyRef.current = nextHistory;
    projectRef.current = nextProject;
    setCircuitHistory(nextHistory);
    setProject(nextProject);
  }

  const undoRef = useRef(handleUndo);
  undoRef.current = handleUndo;
  const redoRef = useRef(handleRedo);
  redoRef.current = handleRedo;

  // Pintasan keyboard global Undo/Redo kanvas (tidak mengambil alih editor teks/input)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.closest('.cm-editor') ||
          target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return;
      }
      const key = e.key.toLowerCase();
      if (key === 'z' && !e.shiftKey) {
        if (historyRef.current.past.length === 0) return;
        e.preventDefault();
        undoRef.current();
      } else if (key === 'y' || (key === 'z' && e.shiftKey)) {
        if (historyRef.current.future.length === 0) return;
        e.preventDefault();
        redoRef.current();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  // Sync theme attribute to <html>
  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
    try {
      localStorage.setItem('kanvas_theme', theme);
    } catch {
      // Abaikan
    }
  }, [theme]);

  // Initial load: catalog + local projects OR shared project (/p/:slug)
  useEffect(() => {
    let active = true;
    fetchCatalog()
      .then(({ components, libraries: libs }) => {
        if (!active) return;
        setCatalog(components);
        setLibraries(libs);
      })
      .catch((e: Error) => {
        if (active) setCatalogError(e.message);
      });

    (async () => {
      const list = await listLocalProjects();
      if (!active) return;
      if (sharedSlug) {
        setLocalProjects(list);
        try {
          const shared = await fetchSharedProject(sharedSlug, getEditToken(sharedSlug));
          if (!active) return;
          setProject(shared.project);
          setSharedViews(shared.views);
          setLastShareSlug(shared.slug);
          if (shared.visibility) setShareVisibility(shared.visibility);
          setSaveLabel('Mode Baca');
        } catch (err) {
          setToast(err instanceof Error ? err.message : 'Gagal memuat proyek bersama.');
        }
        initializedRef.current = true;
        return;
      }

      if (list.length > 0) {
        const lastId = await getLastProjectId();
        const chosen = list.find((p) => p.id === lastId) ?? list[0];
        setLocalProjects(list);
        setProject(chosen);
      } else {
        const starter = createStarterProject();
        await saveLocalProject(starter);
        if (!active) return;
        setLocalProjects([starter]);
        setProject(starter);
      }
      initializedRef.current = true;
    })();

    return () => {
      active = false;
    };
  }, [sharedSlug]);

  // Debounced auto-save to IndexedDB when editing local workspace
  useEffect(() => {
    if (!initializedRef.current || sharedSlug) return;
    setSaveLabel('Menyimpan...');
    if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
    saveTimerRef.current = window.setTimeout(async () => {
      await saveLocalProject(project);
      const updated = await listLocalProjects();
      setLocalProjects(updated);
      setSaveLabel('Tersimpan lokal');
    }, 500);
    return () => {
      if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
    };
  }, [project, sharedSlug]);

  // Auto-hide toast
  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 2600);
    return () => window.clearTimeout(t);
  }, [toast]);

  function stopSimulation() {
    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    if (engineRef.current) {
      try {
        engineRef.current.free();
      } catch {
        // Abaikan jika sudah dibebaskan
      }
      engineRef.current = null;
    }
    setSimRunning(false);
    setSimPaused(false);
    setSimState(null);
    setDebugState(null);
    setPrevRegs(null);
    lastDebugRegsRef.current = null;
  }

  // Bersihkan WASM & animation frame saat komponen unmount
  useEffect(() => {
    return () => {
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
      if (engineRef.current) {
        try {
          engineRef.current.free();
        } catch {
          // Abaikan
        }
        engineRef.current = null;
      }
    };
  }, []);

  // Hindari rebuild Netlist penuh saat hanya properti slider/saklar yang berubah;
  // perubahan properti dikirim langsung lewat set_component_prop.
  const structuralCircuitKey = useMemo(
    () =>
      JSON.stringify({
        c: project.circuit.components.map((c) => [c.uid, c.typeId]),
        w: project.circuit.wires.map((w) => [w.id, w.from.uid, w.from.pin, w.to.uid, w.to.pin]),
      }),
    [project.circuit.components, project.circuit.wires],
  );
  const latestCircuitRef = useRef(project.circuit);
  latestCircuitRef.current = project.circuit;

  // Sinkronkan perubahan struktur rangkaian (tambah/hapus komponen atau kabel) ke WASM
  useEffect(() => {
    const engine = engineRef.current;
    if (!simRunning || !engine) return;
    try {
      engine.update_circuit(
        JSON.stringify({
          components: latestCircuitRef.current.components,
          wires: latestCircuitRef.current.wires,
        }),
      );
    } catch {
      // Abaikan jika rangkaian sedang transisi
    }
  }, [simRunning, structuralCircuitKey]);

  const catalogMap = useMemo(() => {
    const m = new Map<string, CatalogComponent>();
    for (const c of catalog) m.set(c.id, c);
    return m;
  }, [catalog]);

  const filteredCatalog = useMemo(() => {
    const q = searchQ.trim().toLowerCase();
    return catalog.filter((c) => {
      if (catFilter !== 'all' && c.category !== catFilter) return false;
      if (!q) return true;
      return (
        c.name.id.toLowerCase().includes(q) ||
        c.id.toLowerCase().includes(q) ||
        c.subtitle.id.toLowerCase().includes(q)
      );
    });
  }, [catalog, catFilter, searchQ]);

  function addComponentToCanvas(typeId: string, worldX?: number, worldY?: number) {
    if (sharedSlug) return;
    const spec = catalogMap.get(typeId);
    const box = spec ? componentBoxSize(spec) : { w: 60, h: 60 };
    const x =
      worldX ??
      Math.round((240 - project.circuit.viewport.x) / project.circuit.viewport.zoom - box.w / 2 + (project.circuit.components.length % 5) * 24);
    const y =
      worldY ??
      Math.round((200 - project.circuit.viewport.y) / project.circuit.viewport.zoom - box.h / 2 + (project.circuit.components.length % 5) * 24);

    const placed: PlacedComponent = {
      uid: createId(typeId.toLowerCase()),
      typeId,
      x,
      y,
      rotation: 0,
      props: typeId === 'LED' ? { color: '#ef4444' } : {},
    };
    mutateCircuit((circuit) => ({
      ...circuit,
      components: [...circuit.components, placed],
    }));
    setTabletDrawerOpen(false);
    setMobileTab('canvas');
    setToast(`${spec?.name.id ?? typeId} ditambahkan ke kanvas`);
  }

  async function handleCompile(): Promise<CompileResult | null> {
    setCompiling(true);
    setOutputTab('compiler');
    const key = `${project.board}::${project.sketch}`;
    try {
      const res = await compileSketch(project.board, project.sketch);
      setCompileResult(res);
      if (res.ok && (res.hex || res.binBase64)) {
        setCompiledKey(key);
      }
      if (window.innerWidth < 640) {
        setMobileTab('output');
      } else if (window.innerWidth < 1024) {
        setTabletCodeOpen(true);
      }
      return res;
    } catch (e) {
      const errRes: CompileResult = {
        ok: false,
        board: project.board,
        hex: null,
        hexBase64: null,
        binBase64: null,
        stdout: '',
        stderr: '',
        durationMs: 0,
        error: e instanceof Error ? e.message : 'Gagal menghubungi server compiler.',
      };
      setCompileResult(errRes);
      return errRes;
    } finally {
      setCompiling(false);
    }
  }

  function drainTraceFromEngine(engine: SimEngine, forceCommit = false) {
    try {
      const raw = engine.take_logic_trace() as string;
      const batch = JSON.parse(raw) as LogicTraceBatch;
      if (!traceFrozenRef.current || forceCommit) {
        if (batch.events.length > 0) {
          const next = logicEventsRef.current.slice();
          for (const ev of batch.events) {
            if (next.length === 0 || next[next.length - 1].mask !== ev.mask) {
              next.push(ev);
            }
          }
          logicEventsRef.current = next.length > 3000 ? next.slice(-3000) : next;
        }
        if (batch.proto.length > 0) {
          const nextP = protoEventsRef.current.concat(batch.proto);
          protoEventsRef.current = nextP.length > 200 ? nextP.slice(-200) : nextP;
        }
        logicMaskRef.current = batch.currentMask;
        logicCyclesRef.current = batch.cycles;
        if (forceCommit) {
          setLogicEvents(logicEventsRef.current);
          setProtoEvents(protoEventsRef.current);
          setLogicMask(logicMaskRef.current);
          setLogicCycles(logicCyclesRef.current);
        }
      }
    } catch {
      // Abaikan
    }
  }

  function refreshDebugFromEngine(engine: SimEngine) {
    try {
      const raw = engine.get_debug_state() as string;
      const dbg = JSON.parse(raw) as DebugState;
      setPrevRegs(lastDebugRegsRef.current);
      lastDebugRegsRef.current = dbg.regs;
      setDebugState(dbg);
    } catch {
      // Abaikan
    }
  }

  function scheduleSimLoop() {
    if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    let lastTime = performance.now();
    let lastUiCommit = 0;
    let lastTraceCommit = 0;

    const tick = (now: number) => {
      const activeEngine = engineRef.current;
      if (!activeEngine || simPausedRef.current) {
        rafRef.current = null;
        return;
      }
      const dt = Math.min(40, Math.max(4, now - lastTime));
      lastTime = now;

      try {
        const speed = simSpeedRef.current;
        const stepMs = Math.min(50, Math.max(0.5, dt * speed));
        const raw = activeEngine.step_ms(stepMs) as string;
        const snap = JSON.parse(raw) as SimSnapshot;
        if (snap.serialOut) {
          setSerialOutput((prev) => {
            const combined = prev + snap.serialOut;
            return combined.length > 32_000 ? combined.slice(-32_000) : combined;
          });
        }
        drainTraceFromEngine(activeEngine, false);

        if (snap.hitBreakpoint != null) {
          setSimPaused(true);
          simPausedRef.current = true;
          setSimState(snap);
          refreshDebugFromEngine(activeEngine);
          drainTraceFromEngine(activeEngine, true);
          setOutputTab('debug');
          setToast(`Breakpoint tercapai di 0x${snap.hitBreakpoint.toString(16).toUpperCase().padStart(4, '0')}`);
          rafRef.current = null;
          return;
        }

        if (now - lastUiCommit >= 30 || snap.warnings.length > 0) {
          lastUiCommit = now;
          setSimState(snap);
        }
        if (now - lastTraceCommit >= 110) {
          lastTraceCommit = now;
          if (!traceFrozenRef.current) {
            setLogicEvents([...logicEventsRef.current]);
            setProtoEvents([...protoEventsRef.current]);
            setLogicMask(logicMaskRef.current);
            setLogicCycles(logicCyclesRef.current);
          }
          refreshDebugFromEngine(activeEngine);
        }
        rafRef.current = requestAnimationFrame(tick);
      } catch (err) {
        stopSimulation();
        setToast(err instanceof Error ? err.message : 'Simulasi dihentikan karena galat.');
      }
    };

    rafRef.current = requestAnimationFrame(tick);
  }

  async function startSimulation(startPaused: boolean) {
    if (!project.board.startsWith('arduino:avr:')) {
      setOutputTab('compiler');
      setToast('Simulasi WASM hanya mendukung AVR (UNO/Nano/Mega). Board ini mendukung Compile & unduh firmware (.bin/.uf2).');
      return;
    }
    setSimStarting(true);
    try {
      const currentKey = `${project.board}::${project.sketch}`;
      let hexToRun =
        customHex?.hex ??
        (compiledKey === currentKey && compileResult?.ok ? compileResult.hex : null);

      if (!hexToRun) {
        const res = await handleCompile();
        if (!res?.ok || !res.hex) {
          setToast('Compile gagal: perbaiki kode terlebih dahulu');
          return;
        }
        hexToRun = res.hex;
      }

      await ensureWasmReady();
      stopSimulation();

      const circuitJson = JSON.stringify({
        components: project.circuit.components,
        wires: project.circuit.wires,
      });
      const engine = new SimEngine(project.board, hexToRun, circuitJson);
      const localUnixSecs = Math.floor(Date.now() / 1000) - new Date().getTimezoneOffset() * 60;
      engine.set_rtc_epoch(localUnixSecs);
      if (breakpointsRef.current.length > 0) {
        engine.set_breakpoints(JSON.stringify(breakpointsRef.current));
      }
      engineRef.current = engine;
      logicEventsRef.current = [];
      protoEventsRef.current = [];
      logicMaskRef.current = 0;
      logicCyclesRef.current = 0;
      setLogicEvents([]);
      setProtoEvents([]);
      setLogicMask(0);
      setLogicCycles(0);
      setTraceFrozen(false);
      setSerialOutput('');
      setSimRunning(true);
      setSimPaused(startPaused);
      simPausedRef.current = startPaused;
      setOutputTab(startPaused ? 'debug' : 'serial');
      setDebugEpoch((e) => e + 1);
      if (startPaused) engine.capture_snapshot();
      refreshDebugFromEngine(engine);

      if (startPaused) {
        drainTraceFromEngine(engine, true);
        if (window.innerWidth < 640) {
          setMobileTab('output');
        } else if (window.innerWidth < 1024) {
          setTabletCodeOpen(true);
        }
      } else {
        if (window.innerWidth < 640) {
          setMobileTab('canvas');
        }
        scheduleSimLoop();
      }
    } catch (err) {
      stopSimulation();
      setToast(err instanceof Error ? err.message : 'Gagal memulai mesin simulasi WASM.');
    } finally {
      setSimStarting(false);
    }
  }

  async function handleConnectUsb() {
    if (usbBusy || usbConnected) return;
    setUsbBusy(true);
    try {
      const session = await openPhysicalSerial(
        usbBaud,
        (chunk) => {
          setUsbOutput((prev) => {
            const combined = prev + chunk;
            return combined.length > 32_000 ? combined.slice(-32_000) : combined;
          });
        },
        (reason) => {
          usbSessionRef.current = null;
          setUsbConnected(false);
          if (reason) setToast(reason);
        },
      );
      usbSessionRef.current = session;
      setUsbConnected(true);
      setToast(`USB Serial terhubung (${usbBaud} baud)`);
    } catch (err) {
      if (err instanceof Error && err.name !== 'NotFoundError') {
        setToast(err.message);
      }
    } finally {
      setUsbBusy(false);
    }
  }

  async function handleDisconnectUsb() {
    const sess = usbSessionRef.current;
    usbSessionRef.current = null;
    setUsbConnected(false);
    await sess?.close();
  }

  async function handleSendUsb(text: string) {
    try {
      await usbSessionRef.current?.write(text);
    } catch (err) {
      setToast(err instanceof Error ? err.message : 'Gagal mengirim data ke USB.');
    }
  }

  async function handleLoadHexFile(file: File) {
    try {
      const text = await file.text();
      const parsed = parseIntelHex(text);
      setCustomHex({ name: file.name, hex: text, bytes: parsed.byteCount });
      setFlashError(null);
      setFlashStatus(`Firmware ${file.name} dimuat (${parsed.byteCount} byte). Siap dijalankan atau di-flash.`);
      setToast(`File .hex dimuat: ${file.name} (${parsed.byteCount} B)`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Gagal membaca berkas .hex.';
      setFlashError(msg);
      setToast(msg);
    }
  }

  async function handleFlashUsb() {
    setFlashError(null);
    setFlashStatus(null);
    setFlashing(true);
    setFlashProgress(2);
    try {
      if (usbConnected) {
        await handleDisconnectUsb();
      }
      if (!project.board.startsWith('arduino:avr:')) {
        throw new Error('Flash USB otomatis (STK500) hanya untuk Arduino AVR (UNO/Nano). Untuk board ini, unduh berkas firmware (.bin/.uf2) lalu flash secara manual.');
      }
      const currentKey = `${project.board}::${project.sketch}`;
      let hexToFlash =
        customHex?.hex ??
        (compiledKey === currentKey && compileResult?.ok ? compileResult.hex : null);

      if (!hexToFlash) {
        setFlashStatus('Mengompilasi sketch sebelum flash USB...');
        const res = await handleCompile();
        if (!res?.ok || !res.hex) {
          throw new Error('Compile gagal: perbaiki kode sebelum melakukan flash USB.');
        }
        hexToFlash = res.hex;
      }

      await flashAvrStk500v1(hexToFlash, project.board, flashBaud, (pct, msg) => {
        setFlashProgress(pct);
        setFlashStatus(msg);
      });
      setToast('Flash USB selesai.');
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Flash USB gagal.';
      setFlashError(msg);
      setFlashStatus(null);
    } finally {
      setFlashing(false);
    }
  }

  useEffect(() => {
    return () => {
      void usbSessionRef.current?.close();
    };
  }, []);

  function getActiveCircuitSvg(): SVGSVGElement | null {
    return document.querySelector('.circuit-svg') as SVGSVGElement | null;
  }

  async function handleToggleRun() {
    if (simRunning) {
      stopSimulation();
      return;
    }
    await startSimulation(false);
  }

  async function handleDebugButton() {
    if (!simRunning) {
      await startSimulation(true);
      return;
    }
    setSimPaused(true);
    simPausedRef.current = true;
    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    if (engineRef.current) {
      engineRef.current.capture_snapshot();
      refreshDebugFromEngine(engineRef.current);
      drainTraceFromEngine(engineRef.current, true);
    }
    setOutputTab('debug');
    if (window.innerWidth < 640) {
      setMobileTab('output');
    } else if (window.innerWidth < 1024) {
      setTabletCodeOpen(true);
    }
  }

  function handleTogglePause() {
    const engine = engineRef.current;
    if (!simRunning || !engine) return;
    if (simPaused) {
      setSimPaused(false);
      simPausedRef.current = false;
      scheduleSimLoop();
    } else {
      setSimPaused(true);
      simPausedRef.current = true;
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
      engine.capture_snapshot();
      refreshDebugFromEngine(engine);
      drainTraceFromEngine(engine, true);
    }
  }

  function handleStepBack() {
    const engine = engineRef.current;
    if (!simRunning || !simPaused || !engine) return;
    try {
      const raw = engine.step_back() as string;
      setSimState(JSON.parse(raw) as SimSnapshot);
      refreshDebugFromEngine(engine);
    } catch (err) {
      setToast(err instanceof Error ? err.message : 'Belum ada snapshot sebelumnya.');
    }
  }

  function handleStepForward() {
    const engine = engineRef.current;
    if (!simRunning || !simPaused || !engine) return;
    try {
      const raw = engine.step_forward() as string;
      setSimState(JSON.parse(raw) as SimSnapshot);
      refreshDebugFromEngine(engine);
    } catch (err) {
      setToast(err instanceof Error ? err.message : 'Belum ada snapshot berikutnya.');
    }
  }

  function handleJumpSnapshot(index: number) {
    const engine = engineRef.current;
    if (!simRunning || !simPaused || !engine) return;
    try {
      const raw = engine.jump_snapshot(index) as string;
      setSimState(JSON.parse(raw) as SimSnapshot);
      refreshDebugFromEngine(engine);
    } catch (err) {
      setToast(err instanceof Error ? err.message : 'Gagal lompat ke snapshot.');
    }
  }

  function handleReadMemory(start: number, len: number): Uint8Array {
    const engine = engineRef.current;
    if (!engine) return new Uint8Array(0);
    try {
      return engine.read_memory(start, len);
    } catch {
      return new Uint8Array(0);
    }
  }

  function handleStepInstruction() {
    const engine = engineRef.current;
    if (!simRunning || !engine) return;
    try {
      const raw = engine.step_instruction() as string;
      const snap = JSON.parse(raw) as SimSnapshot;
      if (snap.serialOut) {
        setSerialOutput((prev) => {
          const combined = prev + snap.serialOut;
          return combined.length > 32_000 ? combined.slice(-32_000) : combined;
        });
      }
      setSimState(snap);
      refreshDebugFromEngine(engine);
      drainTraceFromEngine(engine, true);
    } catch (err) {
      stopSimulation();
      setToast(err instanceof Error ? err.message : 'Gagal menjalankan langkah instruksi.');
    }
  }

  function handleAddBreakpoint(byteAddr: number) {
    setBreakpoints((prev) => {
      if (prev.includes(byteAddr)) return prev;
      const next = [...prev, byteAddr].sort((a, b) => a - b);
      engineRef.current?.set_breakpoints(JSON.stringify(next));
      return next;
    });
  }

  function handleRemoveBreakpoint(byteAddr: number) {
    setBreakpoints((prev) => {
      const next = prev.filter((a) => a !== byteAddr);
      engineRef.current?.set_breakpoints(JSON.stringify(next));
      return next;
    });
  }

  function handleResetSim() {
    const engine = engineRef.current;
    if (!engine) return;
    engine.reset();
    if (breakpointsRef.current.length > 0) {
      engine.set_breakpoints(JSON.stringify(breakpointsRef.current));
    }
    logicEventsRef.current = [];
    protoEventsRef.current = [];
    logicMaskRef.current = 0;
    logicCyclesRef.current = 0;
    lastDebugRegsRef.current = null;
    setLogicEvents([]);
    setProtoEvents([]);
    setLogicMask(0);
    setLogicCycles(0);
    setSerialOutput('');
    setPrevRegs(null);
    setDebugEpoch((e) => e + 1);
    if (simPausedRef.current) engine.capture_snapshot();
    refreshDebugFromEngine(engine);
    setToast('MCU direset ke t = 0.00 s');
  }

  function handleInteractProp(uid: string, key: string, value: string | number | boolean) {
    if (engineRef.current && simRunning) {
      try {
        engineRef.current.set_component_prop(uid, key, JSON.stringify(value));
      } catch {
        // Abaikan
      }
    }
  }

  function handleJumpToEditorLine(line: number, col = 1) {
    setEditorFocusLoc({ line, col, seq: Date.now() });
    if (window.innerWidth < 640) {
      setMobileTab('code');
    }
  }

  function handleInsertLibrary(lib: CatalogLibrary) {
    if (readOnly) return;
    const res = insertIncludeInSketch(project.sketch, lib.headerName);
    if (!res.inserted) {
      setToast(`#include <${lib.headerName}> sudah ada di baris ${res.line}`);
      handleJumpToEditorLine(res.line, 1);
      return;
    }
    setProject((prev) => ({
      ...prev,
      sketch: res.sketch,
      libraries: prev.libraries.includes(lib.cliName)
        ? prev.libraries
        : [...prev.libraries, lib.cliName],
      updatedAt: new Date().toISOString(),
    }));
    setToast(`#include <${lib.headerName}> ditambahkan ke baris ${res.line}`);
    if (window.innerWidth >= 640) {
      setEditorFocusLoc({ line: res.line, col: 1, seq: Date.now() });
    }
  }

  async function handleForkShared() {
    const forked: KanvasProject = {
      ...project,
      id: createId('proj'),
      title: `${project.title} (Salinan)`,
      updatedAt: new Date().toISOString(),
    };
    await saveLocalProject(forked);
    const list = await listLocalProjects();
    setLocalProjects(list);
    setProject(forked);
    resetHistory();
    setSharedSlug(null);
    window.history.pushState({}, '', '/');
    setSaveLabel('Tersimpan lokal');
    setToast('Proyek disalin ke workspace Anda');
  }

  async function refreshAuth() {
    try {
      const me = await fetchAuthMe();
      setAuth(me);
    } catch {
      // Abaikan jika offline
    }
  }

  const refreshCloudProjects = useCallback(async () => {
    setCloudLoading(true);
    setCloudError(null);
    try {
      const res = await listMyCloudProjects();
      setCloudAccountProjects(res.accountProjects);
      setCloudGuestProjects(res.guestProjects);
    } catch (e) {
      setCloudError(e instanceof Error ? e.message : 'Gagal memuat proyek cloud.');
    } finally {
      setCloudLoading(false);
    }
  }, []);

  useEffect(() => {
    void refreshAuth();
    const params = new URLSearchParams(window.location.search);
    const authErr = params.get('auth_error');
    if (authErr) {
      setAuthError(authErr);
      setAuthOpen(true);
      params.delete('auth_error');
      const next = `${window.location.pathname}${params.toString() ? `?${params.toString()}` : ''}`;
      window.history.replaceState({}, '', next);
    }
    const onPop = () => {
      setRoutePath(window.location.pathname);
      setSharedSlug(detectSharedSlug());
    };
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }, []);

  useEffect(() => {
    if (projectsOpen) {
      void refreshCloudProjects();
    }
  }, [projectsOpen]);

  function navigateTo(path: string) {
    window.history.pushState({}, '', path);
    setRoutePath(path);
    const m = path.match(/^\/p\/([a-zA-Z0-9_-]+)/);
    setSharedSlug(m ? m[1] : null);
  }

  async function handleForkSlug(slug: string) {
    try {
      stopSimulation();
      const meta = await fetchSharedProject(slug, getEditToken(slug));
      const forked: KanvasProject = {
        ...meta.project,
        id: createId('proj'),
        title: `${meta.project.title} (Salinan)`,
        updatedAt: new Date().toISOString(),
      };
      await saveLocalProject(forked);
      const list = await listLocalProjects();
      setLocalProjects(list);
      setProject(forked);
      resetHistory();
      setSharedSlug(null);
      setRoutePath('/');
      window.history.pushState({}, '', '/');
      setSaveLabel('Tersimpan lokal');
      setToast('Proyek disalin ke workspace Anda');
    } catch (e) {
      setToast(e instanceof Error ? e.message : 'Gagal menyalin proyek ke workspace.');
    }
  }

  async function handleClaimGuest() {
    setAuthBusy(true);
    setAuthError(null);
    try {
      const res = await claimGuestProjects();
      setToast(`${res.claimed} proyek perangkat ini dipindahkan ke akun Anda.`);
      await Promise.all([refreshAuth(), refreshCloudProjects()]);
    } catch (e) {
      setAuthError(e instanceof Error ? e.message : 'Gagal mengklaim proyek.');
    } finally {
      setAuthBusy(false);
    }
  }

  async function handleLogout() {
    setAuthBusy(true);
    try {
      await logoutAccount();
      setAuthOpen(false);
      await Promise.all([refreshAuth(), refreshCloudProjects()]);
      setToast('Anda sudah keluar dari akun.');
    } finally {
      setAuthBusy(false);
    }
  }

  async function handlePublishShare() {
    setShareBusy(true);
    setShareError(null);
    try {
      const res = await createSharedProject(project, shareVisibility);
      saveEditToken(res.slug, res.editToken);
      setLastShareSlug(res.slug);
      setShareVisibility(res.visibility);
      await refreshAuth();
    } catch (e) {
      setShareError(e instanceof Error ? e.message : 'Gagal membagikan proyek.');
    } finally {
      setShareBusy(false);
    }
  }

  async function handleUpdateShare() {
    if (!lastShareSlug) return;
    const token = getEditToken(lastShareSlug);
    setShareBusy(true);
    setShareError(null);
    try {
      await updateSharedProject(lastShareSlug, project, token, shareVisibility);
      setToast('Proyek cloud & visibilitas diperbarui');
    } catch (e) {
      setShareError(e instanceof Error ? e.message : 'Gagal memperbarui link.');
    } finally {
      setShareBusy(false);
    }
  }

  function downloadHex() {
    const base = project.title.toLowerCase().replace(/[^a-z0-9]+/g, '-') || 'sketch';
    let blob: Blob;
    let ext: string;
    if (compileResult?.hex) {
      blob = new Blob([compileResult.hex], { type: 'text/plain' });
      ext = 'hex';
    } else if (compileResult?.binBase64) {
      const binStr = atob(compileResult.binBase64);
      const bytes = new Uint8Array(binStr.length);
      for (let i = 0; i < binStr.length; i += 1) bytes[i] = binStr.charCodeAt(i);
      blob = new Blob([bytes], { type: 'application/octet-stream' });
      ext = compileResult.board.startsWith('rp2040:') ? 'uf2' : 'bin';
    } else {
      return;
    }
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `${base}.${ext}`;
    a.click();
    URL.revokeObjectURL(url);
  }

  const readOnly = Boolean(sharedSlug);
  const canUpdateShare = Boolean(lastShareSlug && getEditToken(lastShareSlug));

  const componentDrawerContent = (
    <aside className="pane-components" aria-label="Katalog Komponen">
      <div className="pane-head">
        <span className="pane-title icon-inline">
          <GridComponentsIcon size={15} />
          <span>Komponen ({filteredCatalog.length})</span>
        </span>
        <button
          type="button"
          className="mini-btn icon-btn tablet-only-btn"
          aria-label="Tutup panel komponen"
          onClick={() => setTabletDrawerOpen(false)}
        >
          <CloseIcon size={14} />
        </button>
      </div>
      <div className="drawer-controls">
        <div className="search-wrap">
          <SearchIcon size={14} className="search-icon" />
          <input
            type="search"
            className="text-input search-input"
            placeholder="Cari UNO, OLED, Servo..."
            aria-label="Cari komponen"
            value={searchQ}
            onChange={(e) => setSearchQ(e.target.value)}
          />
        </div>
        <div className="cat-tabs" role="tablist" aria-label="Filter kategori komponen">
          {CAT_LABELS.map((cat) => (
            <button
              key={cat.id}
              type="button"
              role="tab"
              aria-selected={catFilter === cat.id}
              className={`cat-tab ${catFilter === cat.id ? 'is-active' : ''}`}
              onClick={() => setCatFilter(cat.id)}
            >
              {cat.label}
            </button>
          ))}
        </div>
      </div>

      <div className="comp-list">
        {catalogError && (
          <div className="status-banner is-error" role="alert">
            <span>{catalogError}</span>
            <button
              type="button"
              className="banner-close-btn"
              aria-label="Tutup pesan error katalog"
              title="Tutup pesan error"
              onClick={() => setCatalogError(null)}
            >
              <CloseIcon size={13} />
            </button>
          </div>
        )}
        {filteredCatalog.map((c) => (
          <div
            key={c.id}
            draggable={!readOnly}
            onDragStart={(e) => {
              e.dataTransfer.setData('text/kanvas-component', c.id);
              e.dataTransfer.effectAllowed = 'copy';
            }}
            className="comp-card"
          >
            <button
              type="button"
              className="comp-thumb-btn"
              onClick={() => setDetailComp(c)}
              title={`Lihat detail gambar ${c.name.id}`}
              aria-label={`Lihat detail gambar ${c.name.id}`}
            >
              <ComponentThumb spec={c} />
            </button>
            <div className="comp-card-info">
              <div className="comp-card-name">{c.name.id}</div>
              <div className="comp-card-meta">
                <span className="comp-card-sub">{c.subtitle.id}</span>
                <span className="comp-badge">{c.pinCount} pin</span>
              </div>
            </div>
            <div className="comp-card-actions">
              <button
                type="button"
                className="comp-add-btn"
                disabled={readOnly}
                onClick={() => addComponentToCanvas(c.id)}
                title={readOnly ? 'Fork proyek terlebih dahulu untuk mengedit' : `Tambah ${c.name.id} ke kanvas`}
                aria-label={`Tambah ${c.name.id} ke kanvas`}
              >
                <PlusIcon size={14} />
              </button>
            </div>
          </div>
        ))}
      </div>
    </aside>
  );

  const codeAndOutputContent = (
    <section className="pane-right" aria-label="Editor Kode dan Output">
      <div className={`code-section ${mobileTab === 'output' ? 'is-mobile-hidden' : ''}`}>
        <div className="pane-head">
          <div className="pane-head-left">
            <span className="pane-title icon-inline">
              <CodeBracketsIcon size={15} />
              <span>sketch.ino</span>
            </span>
            <select
              aria-label="Pilih board Arduino"
              className="board-select"
              disabled={readOnly}
              value={project.board}
              onChange={(e) =>
                setProject((prev) => ({
                  ...prev,
                  board: e.target.value as KanvasProject['board'],
                }))
              }
            >
              <option value="arduino:avr:uno">Arduino UNO</option>
              <option value="arduino:avr:nano">Arduino Nano</option>
              <option value="arduino:avr:mega">Arduino Mega 2560</option>
              <option value="esp8266:esp8266:nodemcuv2">NodeMCU ESP8266</option>
              <option value="esp8266:esp8266:d1_mini">Wemos D1 Mini</option>
              <option value="esp32:esp32:esp32">ESP32 DevKit V1</option>
              <option value="esp32:esp32:esp32cam">ESP32-CAM</option>
              <option value="rp2040:rp2040:rpipico">Raspberry Pi Pico</option>
              <option value="STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8">STM32 Blue Pill</option>
            </select>
          </div>
          <button
            type="button"
            className="mini-btn icon-btn tablet-only-btn"
            aria-label="Tutup panel kode"
            onClick={() => setTabletCodeOpen(false)}
          >
            <CloseIcon size={14} />
          </button>
        </div>
        <div className="editor-wrap">
          <CodeEditor
            value={project.sketch}
            theme={theme}
            readOnly={readOnly}
            focusLocation={editorFocusLoc}
            onChange={(next) =>
              setProject((prev) => ({
                ...prev,
                sketch: next,
              }))
            }
          />
        </div>
      </div>

      <div className={`output-section ${mobileTab === 'code' ? 'is-mobile-hidden' : ''}`}>
        <div className="pane-head">
          <div className="output-tabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={outputTab === 'compiler'}
              className={`cat-tab icon-inline ${outputTab === 'compiler' ? 'is-active' : ''}`}
              onClick={() => setOutputTab('compiler')}
            >
              {compiling || compileResult ? (
                <span
                  className={`sim-dot ${
                    compiling
                      ? 'is-compiling'
                      : compileResult?.ok
                        ? 'is-running'
                        : 'is-error'
                  }`}
                  aria-hidden="true"
                />
              ) : (
                <TerminalIcon size={14} />
              )}
              <span>Compiler</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={outputTab === 'serial'}
              className={`cat-tab icon-inline ${outputTab === 'serial' ? 'is-active' : ''}`}
              onClick={() => setOutputTab('serial')}
            >
              <span className={`sim-dot ${simRunning && !simPaused ? 'is-running' : ''}`} aria-hidden="true" />
              <span>Serial</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={outputTab === 'signals'}
              className={`cat-tab icon-inline ${outputTab === 'signals' ? 'is-active' : ''}`}
              onClick={() => setOutputTab('signals')}
            >
              <WaveformIcon size={14} />
              <span>Signals</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={outputTab === 'debug'}
              className={`cat-tab icon-inline ${outputTab === 'debug' ? 'is-active' : ''}`}
              onClick={() => {
                setOutputTab('debug');
                if (engineRef.current) refreshDebugFromEngine(engineRef.current);
              }}
            >
              <BugIcon size={14} />
              <span>Debug</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={outputTab === 'libraries'}
              className={`cat-tab icon-inline ${outputTab === 'libraries' ? 'is-active' : ''}`}
              onClick={() => setOutputTab('libraries')}
            >
              <BookLibraryIcon size={14} />
              <span>Lib ({libraries.length})</span>
            </button>
          </div>
        </div>

        <div className="output-body">
          {outputTab === 'compiler' ? (
            <CompilerOutput
              compiling={compiling}
              board={project.board}
              result={compileResult}
              readOnly={readOnly}
              onCompile={() => handleCompile()}
              onDownloadHex={downloadHex}
              onJumpToLine={(line, col) => {
                setEditorFocusLoc({ line, col, seq: Date.now() });
                if (window.innerWidth < 640) {
                  setMobileTab('code');
                }
              }}
            />
          ) : outputTab === 'serial' ? (
            <SerialMonitor
              output={serialOutput}
              running={simRunning}
              baudRate={simState?.baudRate ?? 9600}
              onClear={() => setSerialOutput('')}
              onSend={(text) => engineRef.current?.push_serial_rx(text)}
              usbSupported={usbSupported}
              usbConnected={usbConnected}
              usbBusy={usbBusy}
              usbBaud={usbBaud}
              usbOutput={usbOutput}
              onChangeUsbBaud={setUsbBaud}
              onConnectUsb={() => void handleConnectUsb()}
              onDisconnectUsb={() => void handleDisconnectUsb()}
              onClearUsb={() => setUsbOutput('')}
              onSendUsb={(text) => void handleSendUsb(text)}
              onOpenFlashModal={() => setExportOpen(true)}
            />
          ) : outputTab === 'signals' ? (
            <SignalsPanel
              events={logicEvents}
              proto={protoEvents}
              currentMask={logicMask}
              cycles={logicCycles}
              running={simRunning}
              frozen={traceFrozen}
              onToggleFreeze={() => setTraceFrozen((f) => !f)}
              onClear={() => {
                logicEventsRef.current = [];
                protoEventsRef.current = [];
                setLogicEvents([]);
                setProtoEvents([]);
              }}
            />
          ) : outputTab === 'debug' ? (
            <DebugPanel
              running={simRunning}
              paused={simPaused}
              debugState={debugState}
              prevRegs={prevRegs}
              pinVoltages={simState?.pinVoltages ?? {}}
              breakpoints={breakpoints}
              onStartDebug={() => void startSimulation(true)}
              onTogglePause={handleTogglePause}
              onStep={handleStepInstruction}
              onReset={handleResetSim}
              debugEpoch={debugEpoch}
              onAddBreakpoint={handleAddBreakpoint}
              onRemoveBreakpoint={handleRemoveBreakpoint}
              onStepBack={handleStepBack}
              onStepForward={handleStepForward}
              onJumpSnapshot={handleJumpSnapshot}
              onReadMemory={handleReadMemory}
            />
          ) : (
            <LibrariesPanel
              libraries={libraries}
              sketch={project.sketch}
              readOnly={readOnly}
              onInsertInclude={handleInsertLibrary}
              onJumpToLine={handleJumpToEditorLine}
            />
          )}
        </div>
      </div>
    </section>
  );

  const toastNode = toast ? (
    <div className="toast-pill" role="status" aria-live="polite">
      <span>{toast}</span>
      <button
        type="button"
        className="banner-close-btn"
        aria-label="Tutup notifikasi"
        title="Tutup notifikasi"
        onClick={() => setToast(null)}
      >
        <CloseIcon size={13} />
      </button>
    </div>
  ) : null;

  if (routePath === '/feed' || routePath.startsWith('/feed/')) {
    return (
      <>
        <FeedPage
          theme={theme}
          onToggleTheme={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
          auth={auth}
          catalog={catalog}
          myCloudProjects={[...cloudAccountProjects, ...cloudGuestProjects]}
          onNavigate={navigateTo}
          onOpenAuth={() => {
            setAuthError(null);
            setAuthOpen(true);
          }}
          onForkSlug={handleForkSlug}
          onRefreshCloud={refreshCloudProjects}
        />
        <AuthModal
          open={authOpen}
          auth={auth}
          busy={authBusy}
          error={authError}
          onClose={() => setAuthOpen(false)}
          onClaimGuest={() => void handleClaimGuest()}
          onLogout={() => void handleLogout()}
          onOpenAdmin={() => {
            setAuthOpen(false);
            navigateTo('/admin');
          }}
        />
        {toastNode}
      </>
    );
  }

  if (routePath === '/classes' || routePath.startsWith('/classes/')) {
    return (
      <>
        <ClassesPage
          theme={theme}
          onToggleTheme={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
          auth={auth}
          myCloudProjects={[...cloudAccountProjects, ...cloudGuestProjects]}
          onNavigate={navigateTo}
          onOpenAuth={() => {
            setAuthError(null);
            setAuthOpen(true);
          }}
          onForkSlug={handleForkSlug}
          onRefreshCloud={refreshCloudProjects}
        />
        <AuthModal
          open={authOpen}
          auth={auth}
          busy={authBusy}
          error={authError}
          onClose={() => setAuthOpen(false)}
          onClaimGuest={() => void handleClaimGuest()}
          onLogout={() => void handleLogout()}
          onOpenAdmin={() => {
            setAuthOpen(false);
            navigateTo('/admin');
          }}
        />
        {toastNode}
      </>
    );
  }

  if (routePath === '/admin' || routePath.startsWith('/admin/')) {
    return (
      <AdminPage
        theme={theme}
        onToggleTheme={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
        auth={auth}
        authError={authError}
        onClearAuthError={() => setAuthError(null)}
        onBack={() => navigateTo('/')}
        onAuthChanged={() => void refreshAuth()}
      />
    );
  }

  return (
    <div className="app-shell">
      {/* Top Bar */}
      <header className="topbar">
        <div className="topbar-left">
          <button
            type="button"
            className="btn-secondary icon-btn desktop-only-btn"
            title={catalogOpen ? 'Sembunyikan katalog komponen (A)' : 'Tampilkan katalog komponen (A)'}
            aria-label={catalogOpen ? 'Sembunyikan katalog komponen' : 'Tampilkan katalog komponen'}
            aria-pressed={catalogOpen}
            onClick={() => setCatalogOpen((v) => !v)}
          >
            <PanelLeftIcon size={15} />
          </button>
          <a href="/" className="brand-mark" aria-label="Beranda Simulator IoT">
            <BrandCircuitIcon size={18} className="brand-icon" />
            <span className="brand-name">Kanvas IoT</span>
          </a>
          <nav className="community-nav topbar-community-nav" aria-label="Komunitas">
            <a
              href="/feed"
              className="community-nav-link"
              onClick={(e) => {
                e.preventDefault();
                navigateTo('/feed');
              }}
            >
              <FeedGridIcon size={14} />
              <span>Feed</span>
            </a>
            <a
              href="/classes"
              className="community-nav-link"
              onClick={(e) => {
                e.preventDefault();
                navigateTo('/classes');
              }}
            >
              <UsersGroupIcon size={14} />
              <span>Kelas</span>
            </a>
          </nav>
          <input
            type="text"
            className="title-input"
            aria-label="Judul proyek"
            readOnly={readOnly}
            value={project.title}
            onChange={(e) =>
              setProject((prev) => ({ ...prev, title: e.target.value.slice(0, 100) }))
            }
          />
          <span className="save-pill">{saveLabel}</span>
        </div>

        <div className="topbar-actions">
          {!readOnly && (
            <select
              className="examples-select hide-on-xs"
              aria-label="Muat rangkaian contoh"
              value={selectedExample}
              onChange={(e) => {
                if (e.target.value) void handleLoadExample(e.target.value);
                else setSelectedExample('');
              }}
            >
              <option value="">Contoh...</option>
              {EXAMPLE_TEMPLATES.map((ex) => (
                <option key={ex.id} value={ex.id}>
                  {ex.label}
                </option>
              ))}
            </select>
          )}
          <button
            type="button"
            className="btn-secondary tablet-only-btn"
            onClick={() => setTabletDrawerOpen((v) => !v)}
          >
            <GridComponentsIcon size={15} />
            <span>Komponen</span>
          </button>
          <button
            type="button"
            className="btn-secondary tablet-only-btn"
            onClick={() => setTabletCodeOpen((v) => !v)}
          >
            <CodeBracketsIcon size={15} />
            <span>Kode</span>
          </button>

          {!readOnly && (
            <button
              type="button"
              className="btn-secondary hide-on-xs"
              onClick={() => setProjectsOpen(true)}
            >
              <FolderIcon size={15} />
              <span>Proyek ({localProjects.length})</span>
            </button>
          )}
          {!readOnly && (
            <button
              type="button"
              className="btn-secondary hide-on-xs"
              onClick={() => setShareOpen(true)}
            >
              <ShareIcon size={15} />
              <span>Bagikan</span>
            </button>
          )}
          <button
            type="button"
            className="btn-secondary hide-on-xs"
            onClick={() => setExportOpen(true)}
            title="Ekspor Auto-BOM, .md/.pdf, .svg/.png, .zip, muat .hex, & flash USB"
          >
            <ArchiveZipIcon size={15} />
            <span>Ekspor</span>
          </button>

          <button
            type="button"
            className="btn-secondary"
            disabled={compiling || simStarting}
            onClick={() => handleCompile()}
          >
            <CompileBoltIcon size={15} />
            <span className="hide-on-xs">{compiling ? 'Mengompilasi...' : 'Compile'}</span>
          </button>

          <button
            type="button"
            className="btn-secondary"
            disabled={compiling || simStarting}
            onClick={() => void handleDebugButton()}
            title="Mode Debug: Pause, Step instruksi, Breakpoint, & inspektor register AVR"
          >
            <BugIcon size={15} />
            <span className="hide-on-xs">Debug</span>
          </button>

          <button
            type="button"
            className={`btn-primary ${simRunning ? 'is-sim-running' : ''}`}
            disabled={compiling || simStarting}
            onClick={handleToggleRun}
          >
            {simRunning ? <StopIcon size={14} /> : <PlayIcon size={14} />}
            <span>{simStarting ? 'Menyiapkan...' : simRunning ? 'Hentikan' : 'Jalankan'}</span>
          </button>

          {simRunning && (
            <>
              <select
                className="sim-speed-select hide-on-xs"
                aria-label="Kecepatan simulasi"
                value={String(simSpeed)}
                onChange={(e) => setSimSpeed(Number(e.target.value))}
              >
                <option value="0.1">0.1×</option>
                <option value="0.5">0.5×</option>
                <option value="1">1×</option>
                <option value="4">4×</option>
              </select>
              <button
                type="button"
                className="btn-secondary icon-btn hide-on-xs"
                title={soundMuted ? 'Aktifkan suara buzzer' : 'Bisukan suara buzzer'}
                aria-label={soundMuted ? 'Aktifkan suara buzzer' : 'Bisukan suara buzzer'}
                aria-pressed={soundMuted}
                onClick={() => setSoundMuted((m) => !m)}
              >
                {soundMuted ? <VolumeOffIcon size={14} /> : <VolumeOnIcon size={14} />}
              </button>
              <button
                type="button"
                className="btn-secondary icon-btn hide-on-xs"
                title="Reset simulasi MCU"
                aria-label="Reset simulasi MCU"
                onClick={handleResetSim}
              >
                <RotateCcwIcon size={14} />
              </button>
              <span className="sim-clock mono-num hide-on-xs" title="Waktu simulasi AVR 16 MHz">
                {((simState?.simTimeMs ?? 0) / 1000).toFixed(2)}s
              </span>
            </>
          )}

          <button
            type="button"
            className="btn-secondary icon-btn"
            title={auth?.user ? `Akun: ${auth.user.email}` : 'Masuk atau kelola isolasi perangkat'}
            aria-label={auth?.user ? `Akun ${auth.user.name}` : 'Masuk akun'}
            onClick={() => {
              setAuthError(null);
              setAuthOpen(true);
            }}
          >
            <UserIcon size={15} />
          </button>

          <button
            type="button"
            className="btn-secondary icon-btn"
            title={theme === 'dark' ? 'Ganti ke Mode Terang' : 'Ganti ke Mode Gelap'}
            aria-label={theme === 'dark' ? 'Ganti ke Mode Terang' : 'Ganti ke Mode Gelap'}
            onClick={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
          >
            {theme === 'dark' ? <SunIcon size={16} /> : <MoonIcon size={16} />}
          </button>
        </div>
      </header>

      {auth?.announcementBanner && !announcementHidden && (
        <div className="shared-banner announcement-banner" role="status">
          <span>{auth.announcementBanner}</span>
          <button
            type="button"
            className="banner-close-btn"
            aria-label="Tutup pengumuman"
            onClick={() => setAnnouncementHidden(true)}
          >
            <CloseIcon size={14} />
          </button>
        </div>
      )}

      {/* Shared Project Read-Only Banner */}
      {sharedSlug && !sharedBannerHidden && (
        <div className="shared-banner" role="status">
          <span>
            Proyek bersama <strong>/p/{sharedSlug}</strong> · {sharedViews}x dilihat (Mode baca)
          </span>
          <div className="shared-banner-actions">
            <button type="button" className="btn-primary" onClick={handleForkShared}>
              Fork ke Workspace Saya
            </button>
            <button
              type="button"
              className="banner-close-btn"
              aria-label="Tutup info proyek bersama"
              title="Tutup banner"
              onClick={() => setSharedBannerHidden(true)}
            >
              <CloseIcon size={14} />
            </button>
          </div>
        </div>
      )}

      {/* Main Responsive Workbench */}
      <main className={`workbench ${!catalogOpen ? 'is-catalog-collapsed' : ''}`}>
        {/* Desktop & Mobile/Tablet Component Pane */}
        <div
          className={`slot-components ${tabletDrawerOpen ? 'is-tablet-open' : ''} ${
            mobileTab === 'components' ? 'is-mobile-active' : ''
          }`}
        >
          {componentDrawerContent}
        </div>
        {tabletDrawerOpen && (
          <div className="tablet-backdrop" onClick={() => setTabletDrawerOpen(false)} />
        )}

        {/* Circuit Canvas */}
        <section
          className={`slot-canvas ${mobileTab === 'canvas' ? 'is-mobile-active' : ''}`}
          aria-label="Area Kanvas Rangkaian"
        >
          <CircuitCanvas
            catalogMap={catalogMap}
            components={project.circuit.components}
            wires={project.circuit.wires}
            viewport={project.circuit.viewport}
            activeWireColor={wireColor}
            readOnly={readOnly}
            simState={simState}
            canUndo={circuitHistory.past.length > 0}
            canRedo={circuitHistory.future.length > 0}
            onUndo={handleUndo}
            onRedo={handleRedo}
            onOpenKeys={() => setKeysOpen(true)}
            onChangeWireColor={setWireColor}
            onChangeViewport={(vp) =>
              setProject((prev) => ({
                ...prev,
                circuit: { ...prev.circuit, viewport: vp },
              }))
            }
            onUpdateComponent={(uid, patch, coalesceKey) =>
              mutateCircuit(
                (circuit) => ({
                  ...circuit,
                  components: circuit.components.map((c) =>
                    c.uid === uid ? { ...c, ...patch } : c,
                  ),
                }),
                coalesceKey,
              )
            }
            onInteractProp={handleInteractProp}
            onDeleteComponent={(uid) =>
              mutateCircuit((circuit) => ({
                ...circuit,
                components: circuit.components.filter((c) => c.uid !== uid),
                wires: circuit.wires.filter(
                  (w) => w.from.uid !== uid && w.to.uid !== uid,
                ),
              }))
            }
            onDropNewComponent={(typeId, x, y) => addComponentToCanvas(typeId, x, y)}
            onAddWire={(from: WireEndpoint, to: WireEndpoint) =>
              mutateCircuit((circuit) => ({
                ...circuit,
                wires: [
                  ...circuit.wires,
                  {
                    id: createId('w'),
                    from,
                    to,
                    color: wireColor,
                    waypoints: [],
                  },
                ],
              }))
            }
            onDeleteWire={(id) =>
              mutateCircuit((circuit) => ({
                ...circuit,
                wires: circuit.wires.filter((w) => w.id !== id),
              }))
            }
            onUpdateWireColor={(id, color) =>
              mutateCircuit((circuit) => ({
                ...circuit,
                wires: circuit.wires.map((w) => (w.id === id ? { ...w, color } : w)),
              }))
            }
          />
        </section>

        {/* Code Editor & Output Pane */}
        <div
          className={`slot-right ${tabletCodeOpen ? 'is-tablet-open' : ''} ${
            mobileTab === 'code' || mobileTab === 'output' ? 'is-mobile-active' : ''
          }`}
        >
          {codeAndOutputContent}
        </div>
      </main>

      {/* Mobile Bottom Navigation */}
      <nav className="mobile-bottom-nav" aria-label="Navigasi ruang kerja mobile">
        <button
          type="button"
          className={`mnav-btn ${mobileTab === 'canvas' ? 'is-active' : ''}`}
          aria-pressed={mobileTab === 'canvas'}
          onClick={() => setMobileTab('canvas')}
        >
          <CanvasBoardIcon size={17} />
          <span>Kanvas</span>
        </button>
        <button
          type="button"
          className={`mnav-btn ${mobileTab === 'components' ? 'is-active' : ''}`}
          aria-pressed={mobileTab === 'components'}
          onClick={() => setMobileTab('components')}
        >
          <GridComponentsIcon size={17} />
          <span>Komponen</span>
        </button>
        <button
          type="button"
          className={`mnav-btn ${mobileTab === 'code' ? 'is-active' : ''}`}
          aria-pressed={mobileTab === 'code'}
          onClick={() => setMobileTab('code')}
        >
          <CodeBracketsIcon size={17} />
          <span>Kode</span>
        </button>
        <button
          type="button"
          className={`mnav-btn ${mobileTab === 'output' ? 'is-active' : ''}`}
          aria-pressed={mobileTab === 'output'}
          onClick={() => setMobileTab('output')}
        >
          <TerminalIcon size={17} />
          <span>Output</span>
        </button>
        {!readOnly && (
          <button
            type="button"
            className="mnav-btn"
            onClick={() => setProjectsOpen(true)}
          >
            <FolderIcon size={17} />
            <span>Proyek</span>
          </button>
        )}
      </nav>

      {/* Toast */}
      {toastNode}

      {/* Modals */}
      <ProjectsModal
        open={projectsOpen}
        projects={localProjects}
        activeId={project.id}
        cloudAccountProjects={cloudAccountProjects}
        cloudGuestProjects={cloudGuestProjects}
        cloudLoading={cloudLoading}
        cloudError={cloudError}
        signedIn={Boolean(auth?.user)}
        onClose={() => setProjectsOpen(false)}
        onSelect={(p) => {
          stopSimulation();
          setProject(p);
          resetHistory();
          setCompileResult(null);
          setCompiledKey(null);
          setSerialOutput('');
        }}
        onCreateStarter={async () => {
          stopSimulation();
          const next = createStarterProject(`Blink UNO #${localProjects.length + 1}`);
          await saveLocalProject(next);
          setLocalProjects(await listLocalProjects());
          setProject(next);
          resetHistory();
          setCompileResult(null);
          setCompiledKey(null);
          setSerialOutput('');
          setProjectsOpen(false);
        }}
        onCreateBlank={async () => {
          stopSimulation();
          const next = createBlankProject(`Proyek Baru #${localProjects.length + 1}`);
          await saveLocalProject(next);
          setLocalProjects(await listLocalProjects());
          setProject(next);
          resetHistory();
          setCompileResult(null);
          setCompiledKey(null);
          setSerialOutput('');
          setProjectsOpen(false);
        }}
        onDelete={async (id) => {
          await deleteLocalProject(id);
          const list = await listLocalProjects();
          setLocalProjects(list);
          if (project.id === id && list[0]) {
            setProject(list[0]);
            resetHistory();
          }
        }}
        onExport={() => downloadProjectFile(project)}
        onOpenExportHub={() => setExportOpen(true)}
        onShare={() => {
          setProjectsOpen(false);
          setShareOpen(true);
        }}
        onImportFile={async (file) => {
          try {
            const text = await file.text();
            const parsed = parseProjectFile(text);
            await saveLocalProject(parsed);
            setLocalProjects(await listLocalProjects());
            setProject(parsed);
            resetHistory();
            setProjectsOpen(false);
            setToast(`Berhasil mengimpor "${parsed.title}"`);
          } catch (e) {
            setToast(e instanceof Error ? e.message : 'Gagal membaca berkas.');
          }
        }}
        onOpenCloudSlug={(slug) => navigateTo(`/p/${slug}`)}
        onNavigate={(path) => {
          setProjectsOpen(false);
          navigateTo(path);
        }}
        onChangeCloudVisibility={async (slug, vis) => {
          try {
            await updateProjectVisibility(slug, vis, getEditToken(slug));
            await refreshCloudProjects();
            setToast(`Visibilitas /p/${slug} diubah ke ${vis}`);
          } catch (e) {
            setToast(e instanceof Error ? e.message : 'Gagal mengubah visibilitas.');
          }
        }}
        onDeleteCloudProject={async (slug) => {
          try {
            await deleteCloudProject(slug, getEditToken(slug));
            await Promise.all([refreshCloudProjects(), refreshAuth()]);
            setToast(`Proyek cloud /p/${slug} dihapus.`);
          } catch (e) {
            setToast(e instanceof Error ? e.message : 'Gagal menghapus proyek cloud.');
          }
        }}
        onClaimGuestProjects={() => void handleClaimGuest()}
      />

      <ShareModal
        open={shareOpen}
        shareUrl={lastShareSlug ? `/p/${lastShareSlug}` : null}
        visibility={shareVisibility}
        busy={shareBusy}
        error={shareError}
        hasEditToken={canUpdateShare || Boolean(auth?.user && lastShareSlug)}
        onChangeVisibility={setShareVisibility}
        onClose={() => setShareOpen(false)}
        onClearError={() => setShareError(null)}
        onPublish={handlePublishShare}
        onUpdateExisting={handleUpdateShare}
      />

      <AuthModal
        open={authOpen}
        auth={auth}
        busy={authBusy}
        error={authError}
        onClose={() => setAuthOpen(false)}
        onClaimGuest={() => void handleClaimGuest()}
        onLogout={() => void handleLogout()}
        onOpenAdmin={() => navigateTo('/admin')}
      />

      <ComponentDetailModal
        spec={detailComp}
        readOnly={readOnly}
        onClose={() => setDetailComp(null)}
        onAdd={(typeId) => addComponentToCanvas(typeId)}
      />

      <ExportModal
        open={exportOpen}
        board={project.board}
        bom={bomItems}
        wireCount={project.circuit.wires.length}
        hasHex={Boolean(
          customHex?.hex ||
            (compiledKey === `${project.board}::${project.sketch}` && compileResult?.ok && compileResult.hex),
        )}
        customHexInfo={customHex ? { name: customHex.name, bytes: customHex.bytes } : null}
        usbSupported={usbSupported}
        flashBaud={flashBaud}
        flashing={flashing}
        flashProgress={flashProgress}
        flashStatus={flashStatus}
        flashError={flashError}
        onClose={() => setExportOpen(false)}
        onExportJson={() => {
          downloadProjectFile(project);
          setToast('Berhasil mengunduh .kanvas.json');
        }}
        onExportMd={() => {
          exportMarkdown(project, catalog);
          setToast('Berhasil mengunduh laporan .md + Auto-BOM');
        }}
        onExportPdf={() => {
          const ok = exportPdfReport(project, catalog, getActiveCircuitSvg());
          if (!ok) {
            setToast('Izinkan pop-up browser untuk membuka tampilan cetak PDF.');
          }
        }}
        onExportSvg={() => {
          const ok = exportCircuitSvg(getActiveCircuitSvg(), project.title, theme);
          setToast(ok ? 'Berhasil mengunduh gambar .svg' : 'Kanvas belum tersedia untuk ekspor SVG.');
        }}
        onExportPng={async () => {
          try {
            const ok = await exportCircuitPng(getActiveCircuitSvg(), project.title, theme);
            setToast(ok ? 'Berhasil mengunduh gambar .png' : 'Kanvas belum tersedia untuk ekspor PNG.');
          } catch (err) {
            setToast(err instanceof Error ? err.message : 'Gagal mengekspor PNG.');
          }
        }}
        onExportZip={() => {
          if (project.board.startsWith('esp8266:')) {
        throw new Error('Flash USB otomatis (STK500) hanya untuk Arduino AVR (UNO/Nano). Untuk NodeMCU, unduh berkas .bin lalu flash via esptool.');
      }
      const currentKey = `${project.board}::${project.sketch}`;
          const activeHex =
            customHex?.hex ??
            (compiledKey === currentKey && compileResult?.ok ? compileResult.hex : null);
          exportProjectZip(project, catalog, getActiveCircuitSvg(), theme, activeHex);
          setToast(activeHex ? 'Bundel .zip lengkap (termasuk firmware.hex) diunduh.' : 'Bundel .zip proyek diunduh.');
        }}
        onLoadHexFile={(f) => void handleLoadHexFile(f)}
        onClearCustomHex={() => {
          setCustomHex(null);
          setFlashStatus(null);
          setFlashError(null);
          setToast('Kembali menggunakan hasil compile server.');
        }}
        onChangeFlashBaud={setFlashBaud}
        onFlashUsb={() => void handleFlashUsb()}
      />

      <KeysModal open={keysOpen} onClose={() => setKeysOpen(false)} />
    </div>
  );
};
