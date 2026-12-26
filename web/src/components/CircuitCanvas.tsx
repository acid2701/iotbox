import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  CatalogComponent,
  CatalogPin,
  PlacedComponent,
  SimSnapshot,
  Wire,
  WireEndpoint,
} from '../types';
import { ComponentNode, componentBoxSize, getPinWorldPos } from './ComponentArt';
import {
  AlertCircleIcon,
  CableIcon,
  CloseIcon,
  FitScreenIcon,
  KeyboardIcon,
  MinusIcon,
  PlusIcon,
  RedoIcon,
  RotateCwIcon,
  TrashIcon,
  UndoIcon,
  VoltagePulseIcon,
} from './Icons';

const KEYPAD_KEYS = ['1', '2', '3', 'A', '4', '5', '6', 'B', '7', '8', '9', 'C', '*', '0', '#', 'D'];

interface SliderCfg {
  prop: string;
  label: string;
  min: number;
  max: number;
  step?: number;
  unit: string;
  def: number;
}

const SENSOR_SLIDERS: Record<string, SliderCfg[]> = {
  HCSR04: [{ prop: 'distance', label: 'Jarak', min: 2, max: 400, unit: 'cm', def: 42 }],
  DHT11: [
    { prop: 'temperature', label: 'Suhu', min: 0, max: 50, unit: '°C', def: 27 },
    { prop: 'humidity', label: 'Lembab', min: 20, max: 90, unit: '%', def: 60 },
  ],
  MPU6050: [
    { prop: 'pitch', label: 'Pitch', min: -90, max: 90, unit: '°', def: 0 },
    { prop: 'roll', label: 'Roll', min: -90, max: 90, unit: '°', def: 0 },
  ],
  SOIL_MOISTURE: [{ prop: 'moisture', label: 'Lembab', min: 0, max: 100, unit: '%', def: 40 }],
  MQ2: [{ prop: 'gas', label: 'Gas', min: 0, max: 100, unit: '%', def: 20 }],
  FLAME_SENSOR: [{ prop: 'flame', label: 'Api', min: 0, max: 100, unit: '%', def: 0 }],
  RAIN_SENSOR: [{ prop: 'rain', label: 'Hujan', min: 0, max: 100, unit: '%', def: 0 }],
  SOUND_SENSOR: [{ prop: 'sound', label: 'Suara', min: 0, max: 100, unit: '%', def: 15 }],
  JOYSTICK: [
    { prop: 'joyX', label: 'X', min: 0, max: 100, unit: '%', def: 50 },
    { prop: 'joyY', label: 'Y', min: 0, max: 100, unit: '%', def: 50 },
  ],
  WATER_TANK: [{ prop: 'level', label: 'Air', min: 0, max: 100, unit: '%', def: 45 }],
  LM2596: [{ prop: 'vout', label: 'Vout', min: 1.5, max: 12, step: 0.5, unit: 'V', def: 5 }],
  SOLAR_PANEL: [{ prop: 'voltage', label: 'Surya', min: 0, max: 6, step: 0.5, unit: 'V', def: 5 }],
  DHT22: [
    { prop: 'temperature', label: 'Suhu', min: -40, max: 80, step: 0.5, unit: '°C', def: 26.5 },
    { prop: 'humidity', label: 'Lembab', min: 0, max: 100, step: 0.5, unit: '%', def: 55 },
  ],
  BME280: [
    { prop: 'temperature', label: 'Suhu', min: -40, max: 85, step: 0.5, unit: '°C', def: 26.5 },
    { prop: 'humidity', label: 'Lembab', min: 0, max: 100, step: 1, unit: '%', def: 58 },
    { prop: 'pressure', label: 'Tekanan', min: 300, max: 1100, step: 1, unit: 'hPa', def: 1013 },
  ],
  BH1750: [{ prop: 'lux', label: 'Cahaya', min: 0, max: 50000, step: 50, unit: 'lux', def: 320 }],
  INA219: [
    { prop: 'voltage', label: 'Vbus', min: 0, max: 26, step: 0.5, unit: 'V', def: 5 },
    { prop: 'current', label: 'Arus', min: 0, max: 3200, step: 10, unit: 'mA', def: 250 },
  ],
  DS18B20: [{ prop: 'temperature', label: 'Suhu', min: -55, max: 125, step: 0.5, unit: '°C', def: 26.5 }],
  TCS3200: [
    { prop: 'red', label: 'R', min: 0, max: 255, step: 1, unit: '', def: 180 },
    { prop: 'green', label: 'G', min: 0, max: 255, step: 1, unit: '', def: 120 },
    { prop: 'blue', label: 'B', min: 0, max: 255, step: 1, unit: '', def: 90 },
  ],
  GPS_NEO6M: [
    { prop: 'lat', label: 'Lat', min: -90, max: 90, step: 0.01, unit: '°', def: -6.21 },
    { prop: 'lon', label: 'Lon', min: -180, max: 180, step: 0.01, unit: '°', def: 106.85 },
  ],
};

function voltageToWireColor(v: number | undefined, fallback: string): string {
  if (typeof v !== 'number') return fallback;
  if (v >= 3.3) return '#ef4444';
  if (v <= 0.8) return '#3b82f6';
  return '#f59e0b';
}

export const WIRE_COLORS = [
  { name: 'Merah (5V/VCC)', hex: '#ef4444' },
  { name: 'Hitam (GND)', hex: '#1e293b' },
  { name: 'Kuning', hex: '#f59e0b' },
  { name: 'Hijau', hex: '#22c55e' },
  { name: 'Biru', hex: '#3b82f6' },
  { name: 'Oranye', hex: '#f97316' },
  { name: 'Ungu (SPI/PWM)', hex: '#a855f7' },
  { name: 'Toska (Serial/3.3V)', hex: '#06b6d4' },
  { name: 'Merah Muda (Sensor)', hex: '#ec4899' },
  { name: 'Cokelat (Kontrol/CS)', hex: '#9a5a2c' },
  { name: 'Abu-abu (Netral)', hex: '#64748b' },
  { name: 'Putih (Data/I2C)', hex: '#f1f5f9' },
];

const LED_COLORS = [
  { name: 'Merah', hex: '#ef4444' },
  { name: 'Hijau', hex: '#22c55e' },
  { name: 'Kuning', hex: '#eab308' },
  { name: 'Biru', hex: '#3b82f6' },
  { name: 'Putih', hex: '#f8fafc' },
];

const MIN_ZOOM = 0.25;
const MAX_ZOOM = 2.8;

function clampZoom(z: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Number(z.toFixed(3))));
}

function snap(v: number, grid = 8): number {
  return Math.round(v / grid) * grid;
}

function manhattanPath(ax: number, ay: number, bx: number, by: number): string {
  const dx = Math.abs(bx - ax);
  const dy = Math.abs(by - ay);
  if (dx < 6 || dy < 6) {
    return `M ${ax} ${ay} L ${bx} ${by}`;
  }
  const midY = (ay + by) / 2;
  return `M ${ax} ${ay} L ${ax} ${midY} L ${bx} ${midY} L ${bx} ${by}`;
}

interface PinchState {
  dist0: number;
  midX0: number;
  midY0: number;
  vp0: { x: number; y: number; zoom: number };
}

interface Props {
  catalogMap: Map<string, CatalogComponent>;
  components: PlacedComponent[];
  wires: Wire[];
  viewport: { x: number; y: number; zoom: number };
  activeWireColor: string;
  readOnly: boolean;
  simState?: SimSnapshot | null;
  canUndo?: boolean;
  canRedo?: boolean;
  onUndo?: () => void;
  onRedo?: () => void;
  onOpenKeys?: () => void;
  onChangeWireColor: (hex: string) => void;
  onChangeViewport: (vp: { x: number; y: number; zoom: number }) => void;
  onUpdateComponent: (uid: string, patch: Partial<PlacedComponent>, coalesceKey?: string) => void;
  onInteractProp?: (uid: string, key: string, value: string | number | boolean) => void;
  onDeleteComponent: (uid: string) => void;
  onDropNewComponent: (typeId: string, worldX: number, worldY: number) => void;
  onAddWire: (from: WireEndpoint, to: WireEndpoint) => void;
  onDeleteWire: (id: string) => void;
  onUpdateWireColor: (id: string, color: string) => void;
}

export const CircuitCanvas: React.FC<Props> = ({
  catalogMap,
  components,
  wires,
  viewport,
  activeWireColor,
  readOnly,
  simState,
  canUndo = false,
  canRedo = false,
  onUndo,
  onRedo,
  onOpenKeys,
  onChangeWireColor,
  onChangeViewport,
  onUpdateComponent,
  onInteractProp,
  onDeleteComponent,
  onDropNewComponent,
  onAddWire,
  onDeleteWire,
  onUpdateWireColor,
}) => {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [selectedUid, setSelectedUid] = useState<string | null>(null);
  const [selectedWireId, setSelectedWireId] = useState<string | null>(null);
  const [wiringFrom, setWiringFrom] = useState<WireEndpoint | null>(null);
  const [pointerWorld, setPointerWorld] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [hoverPin, setHoverPin] = useState<string | null>(null);
  const [dragPreview, setDragPreview] = useState<{ uid: string; x: number; y: number } | null>(null);
  const [dismissedWarning, setDismissedWarning] = useState<string | null>(null);
  const [colorByVoltage, setColorByVoltage] = useState(false);

  const activeWarning = simState && simState.warnings.length > 0 ? simState.warnings[0] : null;
  useEffect(() => {
    if (!activeWarning || activeWarning !== dismissedWarning) {
      if (!activeWarning) setDismissedWarning(null);
    }
  }, [activeWarning, dismissedWarning]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT' || target.closest('.cm-editor'))) {
        return;
      }
      if (e.key === 'Escape') {
        setWiringFrom(null);
        setSelectedUid(null);
        setSelectedWireId(null);
      } else if (!readOnly && (e.key === 'r' || e.key === 'R') && selectedUid) {
        const comp = components.find((c) => c.uid === selectedUid);
        if (comp) {
          onUpdateComponent(comp.uid, { rotation: (comp.rotation + 90) % 360 });
        }
      } else if (!readOnly && (e.key === 'Delete' || e.key === 'Backspace')) {
        if (selectedUid) {
          e.preventDefault();
          onDeleteComponent(selectedUid);
          setSelectedUid(null);
        } else if (selectedWireId) {
          e.preventDefault();
          onDeleteWire(selectedWireId);
          setSelectedWireId(null);
        }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [components, onDeleteComponent, onDeleteWire, onUpdateComponent, readOnly, selectedUid, selectedWireId]);

  const viewportRef = useRef(viewport);
  viewportRef.current = viewport;
  const onChangeViewportRef = useRef(onChangeViewport);
  onChangeViewportRef.current = onChangeViewport;

  const activePointersRef = useRef<Map<number, { x: number; y: number }>>(new Map());
  const pinchRef = useRef<PinchState | null>(null);

  const dragRef = useRef<
    | { kind: 'pan'; startX: number; startY: number; vpX: number; vpY: number }
    | { kind: 'comp'; uid: string; startX: number; startY: number; compX: number; compY: number; lastX: number; lastY: number }
    | null
  >(null);

  const effectiveComponents = useMemo(() => {
    if (!dragPreview) return components;
    return components.map((c) =>
      c.uid === dragPreview.uid ? { ...c, x: dragPreview.x, y: dragPreview.y } : c,
    );
  }, [components, dragPreview]);

  const compMap = useMemo(() => {
    const m = new Map<string, PlacedComponent>();
    for (const c of effectiveComponents) m.set(c.uid, c);
    return m;
  }, [effectiveComponents]);

  // Attach non-passive wheel listener and global pointer-up cleanup
  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const vp = viewportRef.current;
      const sensitivity = e.ctrlKey ? 0.01 : 0.0016;
      const factor = Math.exp(-e.deltaY * sensitivity);
      const nextZoom = clampZoom(vp.zoom * factor);
      const rect = el.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const wx = (mx - vp.x) / vp.zoom;
      const wy = (my - vp.y) / vp.zoom;
      onChangeViewportRef.current({
        zoom: nextZoom,
        x: mx - wx * nextZoom,
        y: my - wy * nextZoom,
      });
    };
    const finishDrag = () => {
      const drag = dragRef.current;
      dragRef.current = null;
      setDragPreview(null);
      if (drag && drag.kind === 'comp' && !readOnly && (drag.lastX !== drag.compX || drag.lastY !== drag.compY)) {
        onUpdateComponent(drag.uid, { x: drag.lastX, y: drag.lastY });
      }
    };
    const clearPointer = (e: PointerEvent) => {
      activePointersRef.current.delete(e.pointerId);
      if (activePointersRef.current.size < 2) {
        pinchRef.current = null;
      }
      if (activePointersRef.current.size === 0) {
        finishDrag();
      }
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    window.addEventListener('pointerup', clearPointer);
    window.addEventListener('pointercancel', clearPointer);
    return () => {
      el.removeEventListener('wheel', onWheel);
      window.removeEventListener('pointerup', clearPointer);
      window.removeEventListener('pointercancel', clearPointer);
    };
  }, []);

  function clientToWorld(clientX: number, clientY: number): { x: number; y: number } {
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (clientX - rect.left - viewport.x) / viewport.zoom,
      y: (clientY - rect.top - viewport.y) / viewport.zoom,
    };
  }

  function resolvePinPos(ep: WireEndpoint): { x: number; y: number } | null {
    const placed = compMap.get(ep.uid);
    if (!placed) return null;
    const spec = catalogMap.get(placed.typeId);
    if (!spec) return null;
    const pin = spec.pins.find((p) => p.name === ep.pin);
    if (!pin) return null;
    return getPinWorldPos(placed, spec, pin);
  }

  function handlePointerDownCapture(e: React.PointerEvent<SVGSVGElement>) {
    const map = activePointersRef.current;
    map.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (map.size === 2) {
      const pts = Array.from(map.values());
      const rect = svgRef.current?.getBoundingClientRect();
      if (rect) {
        const dx = pts[1].x - pts[0].x;
        const dy = pts[1].y - pts[0].y;
        const dist0 = Math.max(12, Math.hypot(dx, dy));
        const midX0 = (pts[0].x + pts[1].x) / 2 - rect.left;
        const midY0 = (pts[0].y + pts[1].y) / 2 - rect.top;
        pinchRef.current = {
          dist0,
          midX0,
          midY0,
          vp0: { ...viewportRef.current },
        };
        dragRef.current = null;
      }
    }
  }

  function handleBgPointerDown(e: React.PointerEvent<SVGSVGElement>) {
    if (activePointersRef.current.size >= 2) return;

    if (e.target !== svgRef.current && !(e.target as SVGElement).dataset.bg) {
      return;
    }
    setSelectedUid(null);
    setSelectedWireId(null);
    dragRef.current = {
      kind: 'pan',
      startX: e.clientX,
      startY: e.clientY,
      vpX: viewport.x,
      vpY: viewport.y,
    };
    try {
      (e.currentTarget as Element).setPointerCapture(e.pointerId);
    } catch {
      // Ignore capture errors on synthetic events
    }
  }

  function handlePointerMove(e: React.PointerEvent<SVGSVGElement>) {
    const map = activePointersRef.current;
    if (map.has(e.pointerId)) {
      map.set(e.pointerId, { x: e.clientX, y: e.clientY });
    }

    if (map.size >= 2 && pinchRef.current) {
      const pts = Array.from(map.values());
      const rect = svgRef.current?.getBoundingClientRect();
      if (!rect) return;
      const dist1 = Math.max(12, Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y));
      const midX1 = (pts[0].x + pts[1].x) / 2 - rect.left;
      const midY1 = (pts[0].y + pts[1].y) / 2 - rect.top;
      const { dist0, midX0, midY0, vp0 } = pinchRef.current;
      const nextZoom = clampZoom(vp0.zoom * (dist1 / dist0));
      const wx = (midX0 - vp0.x) / vp0.zoom;
      const wy = (midY0 - vp0.y) / vp0.zoom;
      onChangeViewport({
        zoom: nextZoom,
        x: midX1 - wx * nextZoom,
        y: midY1 - wy * nextZoom,
      });
      return;
    }

    if (wiringFrom) {
      setPointerWorld(clientToWorld(e.clientX, e.clientY));
    }
    const drag = dragRef.current;
    if (!drag) return;
    if (drag.kind === 'pan') {
      onChangeViewport({
        ...viewport,
        x: drag.vpX + (e.clientX - drag.startX),
        y: drag.vpY + (e.clientY - drag.startY),
      });
    } else if (drag.kind === 'comp' && !readOnly) {
      const dx = (e.clientX - drag.startX) / viewport.zoom;
      const dy = (e.clientY - drag.startY) / viewport.zoom;
      const nx = snap(drag.compX + dx);
      const ny = snap(drag.compY + dy);
      drag.lastX = nx;
      drag.lastY = ny;
      setDragPreview({ uid: drag.uid, x: nx, y: ny });
    }
  }

  function handlePointerUp(e: React.PointerEvent<SVGSVGElement>) {
    activePointersRef.current.delete(e.pointerId);
    if (activePointersRef.current.size < 2) {
      pinchRef.current = null;
    }
    const drag = dragRef.current;
    dragRef.current = null;
    setDragPreview(null);
    if (drag && drag.kind === 'comp' && !readOnly && (drag.lastX !== drag.compX || drag.lastY !== drag.compY)) {
      onUpdateComponent(drag.uid, { x: drag.lastX, y: drag.lastY });
    }
  }

  function handleDrop(e: React.DragEvent<SVGSVGElement>) {
    e.preventDefault();
    if (readOnly) return;
    const typeId = e.dataTransfer.getData('text/kanvas-component');
    if (!typeId) return;
    const spec = catalogMap.get(typeId);
    const pt = clientToWorld(e.clientX, e.clientY);
    const box = spec ? componentBoxSize(spec) : { w: 60, h: 60 };
    onDropNewComponent(typeId, snap(pt.x - box.w / 2), snap(pt.y - box.h / 2));
  }

  function handlePinClick(uid: string, pin: CatalogPin) {
    if (readOnly) return;
    const endpoint: WireEndpoint = { uid, pin: pin.name };
    if (!wiringFrom) {
      setWiringFrom(endpoint);
      const pos = resolvePinPos(endpoint);
      if (pos) setPointerWorld(pos);
      return;
    }
    if (wiringFrom.uid === uid && wiringFrom.pin === pin.name) {
      setWiringFrom(null);
      return;
    }
    onAddWire(wiringFrom, endpoint);
    setWiringFrom(null);
  }

  function zoomCentered(deltaFactor: number) {
    const rect = svgRef.current?.getBoundingClientRect();
    const nextZoom = clampZoom(viewport.zoom * deltaFactor);
    if (!rect) {
      onChangeViewport({ ...viewport, zoom: nextZoom });
      return;
    }
    const cx = rect.width / 2;
    const cy = rect.height / 2;
    const wx = (cx - viewport.x) / viewport.zoom;
    const wy = (cy - viewport.y) / viewport.zoom;
    onChangeViewport({
      zoom: nextZoom,
      x: cx - wx * nextZoom,
      y: cy - wy * nextZoom,
    });
  }

  function fitCanvas() {
    if (components.length === 0 || !svgRef.current) {
      onChangeViewport({ x: 40, y: 24, zoom: 0.85 });
      return;
    }
    const rect = svgRef.current.getBoundingClientRect();
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const c of components) {
      const spec = catalogMap.get(c.typeId);
      const box = spec ? componentBoxSize(spec) : { w: 80, h: 80 };
      minX = Math.min(minX, c.x);
      minY = Math.min(minY, c.y);
      maxX = Math.max(maxX, c.x + box.w);
      maxY = Math.max(maxY, c.y + box.h);
    }
    const pad = 48;
    const spanW = Math.max(120, maxX - minX + pad * 2);
    const spanH = Math.max(120, maxY - minY + pad * 2);
    const zoom = clampZoom(Math.min(1.25, Math.max(0.4, Math.min(rect.width / spanW, rect.height / spanH))));
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    onChangeViewport({
      zoom,
      x: rect.width / 2 - cx * zoom,
      y: rect.height / 2 - cy * zoom,
    });
  }

  const selectedComp = selectedUid ? compMap.get(selectedUid) : undefined;
  const selectedSpec = selectedComp ? catalogMap.get(selectedComp.typeId) : undefined;
  const selectedWire = selectedWireId ? wires.find((w) => w.id === selectedWireId) : undefined;
  const liveOrigin = wiringFrom ? resolvePinPos(wiringFrom) : null;

  return (
    <div
      className="canvas-stage"
      onKeyDown={(e) => {
        if (e.key === 'Escape') setWiringFrom(null);
        if ((e.key === 'Delete' || e.key === 'Backspace') && !readOnly) {
          if (selectedUid) {
            onDeleteComponent(selectedUid);
            setSelectedUid(null);
          } else if (selectedWireId) {
            onDeleteWire(selectedWireId);
            setSelectedWireId(null);
          }
        }
      }}
      tabIndex={0}
      aria-label="Kanvas Rangkaian Elektronika"
    >
      {/* Top floating wire color & selection bar */}
      <div className="canvas-overlay-top">
        {!readOnly && (
          <div className="history-controls" role="group" aria-label="Riwayat perubahan kanvas">
            <button
              type="button"
              className="mini-btn icon-btn"
              disabled={!canUndo}
              title="Urungkan perubahan kanvas (Ctrl+Z)"
              aria-label="Urungkan perubahan kanvas"
              onClick={onUndo}
            >
              <UndoIcon size={14} />
            </button>
            <button
              type="button"
              className="mini-btn icon-btn"
              disabled={!canRedo}
              title="Ulangi perubahan kanvas (Ctrl+Y)"
              aria-label="Ulangi perubahan kanvas"
              onClick={onRedo}
            >
              <RedoIcon size={14} />
            </button>
          </div>
        )}

        <div className="wire-palette" role="group" aria-label="Pilih warna kabel">
          <span className="overlay-label icon-inline">
            <CableIcon size={14} />
            <span>Kabel</span>
          </span>
          <div
            className="swatch-scroll"
            onWheel={(e) => {
              if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
                e.currentTarget.scrollLeft += e.deltaY;
              }
            }}
          >
            {WIRE_COLORS.map((wc) => (
              <button
                key={wc.hex}
                type="button"
                className={`swatch-btn ${activeWireColor === wc.hex ? 'is-active' : ''}`}
                style={{ backgroundColor: wc.hex }}
                title={wc.name}
                aria-label={`Warna kabel ${wc.name}`}
                aria-pressed={activeWireColor === wc.hex}
                onClick={() => onChangeWireColor(wc.hex)}
              />
            ))}
          </div>
          <button
            type="button"
            className={`mini-btn icon-btn ${colorByVoltage ? 'is-active' : ''}`}
            title="Warnai kabel berdasarkan tegangan simulasi (merah ≥3.3V, kuning PWM/analog, biru ≤0.8V)"
            aria-label="Warnai kabel berdasarkan tegangan"
            aria-pressed={colorByVoltage}
            onClick={() => setColorByVoltage((v) => !v)}
          >
            <VoltagePulseIcon size={14} />
          </button>
        </div>

        {wiringFrom && (
          <div className="canvas-pill is-wiring">
            <span>Klik pin tujuan untuk menyambung kabel</span>
            <button
              type="button"
              className="mini-btn"
              onClick={() => setWiringFrom(null)}
            >
              <CloseIcon size={13} />
              <span>Batal</span>
            </button>
          </div>
        )}

        {selectedComp && selectedSpec && !readOnly && (
          <div className="canvas-pill">
            <span className="pill-title">{selectedSpec.name.id}</span>
            {selectedComp.typeId === 'LED' && (
              <div className="inline-swatches">
                {LED_COLORS.map((lc) => (
                  <button
                    key={lc.hex}
                    type="button"
                    className={`swatch-btn ${selectedComp.props.color === lc.hex ? 'is-active' : ''}`}
                    style={{ backgroundColor: lc.hex }}
                    aria-label={`Warna LED ${lc.name}`}
                    onClick={() =>
                      onUpdateComponent(selectedComp.uid, {
                        props: { ...selectedComp.props, color: lc.hex },
                      })
                    }
                  />
                ))}
              </div>
            )}
            {(selectedComp.typeId === 'POT' || selectedComp.typeId === 'LDR') && (
              <label className="inline-range">
                <span>{selectedComp.typeId === 'POT' ? 'Putar' : 'Cahaya'}</span>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={Math.round(
                    Number(
                      selectedComp.props[selectedComp.typeId === 'POT' ? 'knob' : 'light'] ?? 0.5,
                    ) * 100,
                  )}
                  onChange={(e) => {
                    const key = selectedComp.typeId === 'POT' ? 'knob' : 'light';
                    const val = Number(e.target.value) / 100;
                    onUpdateComponent(
                      selectedComp.uid,
                      { props: { ...selectedComp.props, [key]: val } },
                      `prop:${selectedComp.uid}:${key}`,
                    );
                    onInteractProp?.(selectedComp.uid, key, val);
                  }}
                />
              </label>
            )}
            {(selectedComp.typeId === 'RESISTOR' || selectedComp.typeId === 'RESISTOR10K') && (
              <select
                aria-label="Nilai resistor"
                className="board-select"
                value={String(
                  selectedComp.props.resistance ??
                    (selectedComp.typeId === 'RESISTOR10K' ? 10000 : 220),
                )}
                onChange={(e) => {
                  const val = Number(e.target.value);
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, resistance: val },
                  });
                  onInteractProp?.(selectedComp.uid, 'resistance', val);
                }}
              >
                <option value="220">220 Ω</option>
                <option value="330">330 Ω</option>
                <option value="1000">1 kΩ</option>
                <option value="4700">4.7 kΩ</option>
                <option value="10000">10 kΩ</option>
              </select>
            )}
            {selectedComp.typeId === 'SLIDE_SWITCH' && (
              <button
                type="button"
                className="mini-btn"
                onClick={() => {
                  const next = Number(selectedComp.props.position ?? 0) >= 0.5 ? 0 : 1;
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, position: next },
                  });
                  onInteractProp?.(selectedComp.uid, 'position', next);
                }}
              >
                Posisi {Number(selectedComp.props.position ?? 0) >= 0.5 ? '2' : '1'}
              </button>
            )}
            {selectedComp.typeId === 'BUTTON' && (
              <button
                type="button"
                className="mini-btn"
                onClick={() => {
                  const next = !selectedComp.props.pressed;
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, pressed: next },
                  });
                  onInteractProp?.(selectedComp.uid, 'pressed', next);
                }}
              >
                {selectedComp.props.pressed ? 'Lepas' : 'Tahan'}
              </button>
            )}
            {SENSOR_SLIDERS[selectedComp.typeId]?.map((cfg) => {
              const cur = Number(selectedComp.props[cfg.prop] ?? cfg.def);
              return (
                <label key={cfg.prop} className="inline-range">
                  <span className="mono-num">
                    {cfg.label}: {cur}{cfg.unit}
                  </span>
                  <input
                    type="range"
                    min={cfg.min}
                    max={cfg.max}
                    step={cfg.step ?? 1}
                    value={cur}
                    onChange={(e) => {
                      const val = Number(e.target.value);
                      onUpdateComponent(
                        selectedComp.uid,
                        { props: { ...selectedComp.props, [cfg.prop]: val } },
                        `prop:${selectedComp.uid}:${cfg.prop}`,
                      );
                      onInteractProp?.(selectedComp.uid, cfg.prop, val);
                    }}
                  />
                </label>
              );
            })}
            {(selectedComp.typeId === 'PIR' || selectedComp.typeId === 'IR_SENSOR') && (() => {
              const key = selectedComp.typeId === 'PIR' ? 'motion' : 'detected';
              const active = Boolean(selectedComp.props[key]);
              return (
                <button
                  type="button"
                  className={`mini-btn ${active ? 'is-active' : ''}`}
                  onClick={() => {
                    onUpdateComponent(selectedComp.uid, {
                      props: { ...selectedComp.props, [key]: !active },
                    });
                    onInteractProp?.(selectedComp.uid, key, !active);
                  }}
                >
                  {selectedComp.typeId === 'PIR'
                    ? active ? 'Gerak: Ada' : 'Gerak: Sepi'
                    : active ? 'Objek: Dekat' : 'Objek: Kosong'}
                </button>
              );
            })()}
            {selectedComp.typeId === 'KEYPAD4X4' && (
              <div className="keypad-mini" role="group" aria-label="Tombol Keypad 4x4">
                {KEYPAD_KEYS.map((k) => (
                  <button
                    key={k}
                    type="button"
                    className={`keypad-mini-btn ${selectedComp.props.pressedKey === k ? 'is-active' : ''}`}
                    onClick={() => {
                      const uid = selectedComp.uid;
                      onUpdateComponent(uid, { props: { ...selectedComp.props, pressedKey: k } }, `kp:${uid}`);
                      onInteractProp?.(uid, 'pressedKey', k);
                      window.setTimeout(() => {
                        const latest = compMap.get(uid);
                        if (latest) {
                          onUpdateComponent(uid, { props: { ...latest.props, pressedKey: '' } }, `kp:${uid}`);
                        }
                        onInteractProp?.(uid, 'pressedKey', '');
                      }, 220);
                    }}
                  >
                    {k}
                  </button>
                ))}
              </div>
            )}
            {selectedComp.typeId === 'DIP_SWITCH' && (
              <div className="inline-swatches" role="group" aria-label="Saklar DIP 4-channel">
                {[1, 2, 3, 4].map((ch) => {
                  const key = `sw${ch}`;
                  const on = Boolean(selectedComp.props[key]);
                  return (
                    <button
                      key={ch}
                      type="button"
                      className={`mini-btn ${on ? 'is-active' : ''}`}
                      onClick={() => {
                        onUpdateComponent(selectedComp.uid, {
                          props: { ...selectedComp.props, [key]: !on },
                        });
                        onInteractProp?.(selectedComp.uid, key, !on);
                      }}
                    >
                      S{ch}:{on ? 'ON' : 'OFF'}
                    </button>
                  );
                })}
              </div>
            )}
            {selectedComp.typeId === 'BATTERY18650' && (
              <select
                aria-label="Tegangan baterai"
                className="board-select"
                value={String(selectedComp.props.voltage ?? 3.7)}
                onChange={(e) => {
                  const val = Number(e.target.value);
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, voltage: val },
                  });
                  onInteractProp?.(selectedComp.uid, 'voltage', val);
                }}
              >
                <option value="3.7">3.7 V</option>
                <option value="5">5.0 V</option>
                <option value="7.4">7.4 V</option>
                <option value="9">9.0 V</option>
                <option value="12">12.0 V</option>
              </select>
            )}
            {(selectedComp.typeId === 'JOYSTICK' || selectedComp.typeId === 'ROTARY_ENCODER') && (
              <button
                type="button"
                className={`mini-btn ${selectedComp.props.pressed ? 'is-active' : ''}`}
                onClick={() => {
                  const next = !selectedComp.props.pressed;
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, pressed: next },
                  });
                  onInteractProp?.(selectedComp.uid, 'pressed', next);
                }}
              >
                {selectedComp.props.pressed ? 'SW: Tekan' : 'SW: Lepas'}
              </button>
            )}
            {selectedComp.typeId === 'ROTARY_ENCODER' && (
              <div className="inline-swatches">
                <button
                  type="button"
                  className="mini-btn"
                  aria-label="Putar encoder berlawanan jarum jam"
                  onClick={() => {
                    const next = Number(selectedComp.props.encStep ?? 0) - 1;
                    onUpdateComponent(selectedComp.uid, {
                      props: { ...selectedComp.props, encStep: next },
                    });
                    onInteractProp?.(selectedComp.uid, 'encStep', next);
                  }}
                >
                  CCW (−)
                </button>
                <button
                  type="button"
                  className="mini-btn"
                  aria-label="Putar encoder searah jarum jam"
                  onClick={() => {
                    const next = Number(selectedComp.props.encStep ?? 0) + 1;
                    onUpdateComponent(selectedComp.uid, {
                      props: { ...selectedComp.props, encStep: next },
                    });
                    onInteractProp?.(selectedComp.uid, 'encStep', next);
                  }}
                >
                  CW (+)
                </button>
              </div>
            )}
            {selectedComp.typeId === 'RFID_RC522' && (
              <>
                <button
                  type="button"
                  className={`mini-btn ${selectedComp.props.cardPresent ? 'is-active' : ''}`}
                  onClick={() => {
                    const next = !selectedComp.props.cardPresent;
                    onUpdateComponent(selectedComp.uid, {
                      props: { ...selectedComp.props, cardPresent: next },
                    });
                    onInteractProp?.(selectedComp.uid, 'cardPresent', next);
                  }}
                >
                  {selectedComp.props.cardPresent ? 'Cabut Kartu' : 'Tempel Kartu'}
                </button>
                <select
                  aria-label="Pilih UID kartu RFID"
                  className="board-select"
                  value={String(selectedComp.props.cardUid ?? 'DE AD BE EF')}
                  onChange={(e) => {
                    onUpdateComponent(selectedComp.uid, {
                      props: { ...selectedComp.props, cardUid: e.target.value },
                    });
                    onInteractProp?.(selectedComp.uid, 'cardUid', e.target.value);
                  }}
                >
                  <option value="DE AD BE EF">DE AD BE EF</option>
                  <option value="12 34 56 78">12 34 56 78</option>
                  <option value="A1 B2 C3 D4">A1 B2 C3 D4</option>
                </select>
              </>
            )}
            {selectedComp.typeId === 'RELAY_4CH' && (
              <button
                type="button"
                className={`mini-btn ${selectedComp.props.activeLow ? 'is-active' : ''}`}
                onClick={() => {
                  const next = !selectedComp.props.activeLow;
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, activeLow: next },
                  });
                  onInteractProp?.(selectedComp.uid, 'activeLow', next);
                }}
              >
                {selectedComp.props.activeLow ? 'Mode: Active-LOW' : 'Mode: Active-HIGH'}
              </button>
            )}
            {selectedComp.typeId === 'MICROSD_MODULE' && (
              <button
                type="button"
                className={`mini-btn ${selectedComp.props.cardInserted !== false ? 'is-active' : ''}`}
                onClick={() => {
                  const next = selectedComp.props.cardInserted === false;
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, cardInserted: next },
                  });
                  onInteractProp?.(selectedComp.uid, 'cardInserted', next);
                }}
              >
                {selectedComp.props.cardInserted !== false ? 'Kartu: Terpasang' : 'Kartu: Kosong'}
              </button>
            )}
            {selectedComp.typeId === 'CONVEYOR' && (
              <button
                type="button"
                className={`mini-btn ${selectedComp.props.boxDetected ? 'is-active' : ''}`}
                onClick={() => {
                  const next = !selectedComp.props.boxDetected;
                  onUpdateComponent(selectedComp.uid, {
                    props: { ...selectedComp.props, boxDetected: next },
                  });
                  onInteractProp?.(selectedComp.uid, 'boxDetected', next);
                }}
              >
                {selectedComp.props.boxDetected ? 'IR: Ada Paket' : 'IR: Kosong'}
              </button>
            )}
            {selectedComp.typeId === 'TEXT_NOTE' && (
              <input
                type="text"
                aria-label="Isi catatan"
                className="title-input"
                style={{ width: 170 }}
                value={String(selectedComp.props.text ?? 'Catatan rangkaian')}
                onChange={(e) =>
                  onUpdateComponent(
                    selectedComp.uid,
                    { props: { ...selectedComp.props, text: e.target.value.slice(0, 60) } },
                    `note:${selectedComp.uid}`,
                  )
                }
              />
            )}
            <button
              type="button"
              className="mini-btn"
              title="Putar komponen 90 derajat"
              aria-label="Putar komponen 90 derajat"
              onClick={() =>
                onUpdateComponent(selectedComp.uid, {
                  rotation: (selectedComp.rotation + 90) % 360,
                })
              }
            >
              <RotateCwIcon size={13} />
              <span>90°</span>
            </button>
            <button
              type="button"
              className="mini-btn is-danger"
              title="Hapus komponen"
              aria-label="Hapus komponen"
              onClick={() => {
                onDeleteComponent(selectedComp.uid);
                setSelectedUid(null);
              }}
            >
              <TrashIcon size={13} />
              <span>Hapus</span>
            </button>
          </div>
        )}

        {selectedWire && !readOnly && (
          <div className="canvas-pill">
            <span className="pill-title">Kabel dipilih</span>
            <div
              className="inline-swatches swatch-scroll"
              onWheel={(e) => {
                if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
                  e.currentTarget.scrollLeft += e.deltaY;
                }
              }}
            >
              {WIRE_COLORS.map((wc) => (
                <button
                  key={wc.hex}
                  type="button"
                  className={`swatch-btn ${selectedWire.color === wc.hex ? 'is-active' : ''}`}
                  style={{ backgroundColor: wc.hex }}
                  aria-label={`Ubah warna kabel ke ${wc.name}`}
                  onClick={() => onUpdateWireColor(selectedWire.id, wc.hex)}
                />
              ))}
            </div>
            <button
              type="button"
              className="mini-btn is-danger"
              aria-label="Putus kabel"
              onClick={() => {
                onDeleteWire(selectedWire.id);
                setSelectedWireId(null);
              }}
            >
              <TrashIcon size={13} />
              <span>Putus</span>
            </button>
          </div>
        )}
        {activeWarning && activeWarning !== dismissedWarning && (
          <div className="canvas-pill is-warning" role="status">
            <AlertCircleIcon size={14} />
            <span>{activeWarning}</span>
            <button
              type="button"
              className="banner-close-btn"
              aria-label="Tutup peringatan simulasi"
              title="Tutup peringatan"
              onClick={() => setDismissedWarning(activeWarning)}
            >
              <CloseIcon size={13} />
            </button>
          </div>
        )}
      </div>

      {/* Main SVG Workspace */}
      <svg
        ref={svgRef}
        className="circuit-svg"
        onPointerDownCapture={handlePointerDownCapture}
        onPointerDown={handleBgPointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        onDragOver={(e) => e.preventDefault()}
        onDrop={handleDrop}
      >
        <defs>
          <pattern
            id="kanvas-dot-grid"
            width={16 * viewport.zoom}
            height={16 * viewport.zoom}
            patternUnits="userSpaceOnUse"
            patternTransform={`translate(${viewport.x % (16 * viewport.zoom)}, ${viewport.y % (16 * viewport.zoom)})`}
          >
            <circle cx={1} cy={1} r={1.1} fill="var(--circuit-grid)" />
          </pattern>
        </defs>
        <rect
          data-bg="1"
          x={0}
          y={0}
          width="100%"
          height="100%"
          fill="var(--circuit-bg)"
        />
        <rect
          data-bg="1"
          x={0}
          y={0}
          width="100%"
          height="100%"
          fill="url(#kanvas-dot-grid)"
        />

        <g transform={`translate(${viewport.x}, ${viewport.y}) scale(${viewport.zoom})`}>
          {effectiveComponents.map((placed) => {
            const spec = catalogMap.get(placed.typeId);
            if (!spec) return null;
            return (
              <ComponentNode
                key={placed.uid}
                spec={spec}
                placed={placed}
                selected={selectedUid === placed.uid}
                wiringFrom={wiringFrom}
                simState={simState}
                readOnly={readOnly}
                onInteractProp={(uid, key, val) => {
                  const target = compMap.get(uid);
                  if (target) {
                    onUpdateComponent(
                      uid,
                      { props: { ...target.props, [key]: val } },
                      key === 'pressed' ? 'skip' : undefined,
                    );
                  }
                  onInteractProp?.(uid, key, val);
                }}
                onBodyPointerDown={(e) => {
                  if (activePointersRef.current.size >= 2) {
                    return;
                  }
                  e.stopPropagation();
                  setSelectedUid(placed.uid);
                  setSelectedWireId(null);
                  if (readOnly) return;
                  dragRef.current = {
                    kind: 'comp',
                    uid: placed.uid,
                    startX: e.clientX,
                    startY: e.clientY,
                    compX: placed.x,
                    compY: placed.y,
                    lastX: placed.x,
                    lastY: placed.y,
                  };
                }}
                onPinClick={(_e, pin) => handlePinClick(placed.uid, pin)}
                onHoverPin={setHoverPin}
              />
            );
          })}

          {wires.map((w) => {
            const a = resolvePinPos(w.from);
            const b = resolvePinPos(w.to);
            if (!a || !b) return null;
            const d = manhattanPath(a.x, a.y, b.x, b.y);
            const isSel = selectedWireId === w.id;
            return (
              <g
                key={w.id}
                style={{ cursor: 'pointer' }}
                onClick={(e) => {
                  e.stopPropagation();
                  setSelectedWireId(w.id);
                  setSelectedUid(null);
                }}
              >
                <path d={d} fill="none" stroke="transparent" strokeWidth={14} />
                <path
                  d={d}
                  fill="none"
                  stroke={isSel ? 'var(--accent)' : 'var(--wire-outline)'}
                  strokeWidth={isSel ? 6 : 4.5}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
                <path
                  d={d}
                  fill="none"
                  stroke={
                    colorByVoltage && simState
                      ? voltageToWireColor(
                          simState.pinVoltages?.[`${w.from.uid}:${w.from.pin}`] ??
                            simState.pinVoltages?.[`${w.to.uid}:${w.to.pin}`],
                          w.color,
                        )
                      : w.color
                  }
                  strokeWidth={3}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              </g>
            );
          })}

          {liveOrigin && (
            <path
              d={manhattanPath(liveOrigin.x, liveOrigin.y, pointerWorld.x, pointerWorld.y)}
              fill="none"
              stroke={activeWireColor}
              strokeWidth={2.5}
              strokeDasharray="6 4"
              pointerEvents="none"
            />
          )}
        </g>
      </svg>

      {components.length === 0 && (
        <div className="canvas-empty-hint" role="status">
          <strong>Kanvas kosong</strong>
          <span>Tambahkan papan dan komponen dari katalog untuk mulai merangkai.</span>
        </div>
      )}

      {/* Bottom status & zoom controls */}
      <div className="canvas-overlay-bottom">
        <div className="pin-readout" aria-live="polite">
          {hoverPin ?? 'Cubit atau gulir untuk zoom · Drag untuk geser · Klik 2 pin untuk kabel'}
        </div>
        <div className="zoom-controls" role="group" aria-label="Kontrol zoom kanvas">
          <button
            type="button"
            className="mini-btn icon-btn"
            title="Perkecil kanvas"
            aria-label="Perkecil kanvas"
            onClick={() => zoomCentered(0.88)}
          >
            <MinusIcon size={14} />
          </button>
          <span className="zoom-pct">{Math.round(viewport.zoom * 100)}%</span>
          <button
            type="button"
            className="mini-btn icon-btn"
            title="Perbesar kanvas"
            aria-label="Perbesar kanvas"
            onClick={() => zoomCentered(1.14)}
          >
            <PlusIcon size={14} />
          </button>
          <button
            type="button"
            className="mini-btn"
            title="Sesuaikan seluruh rangkaian ke layar"
            aria-label="Pas layar"
            onClick={fitCanvas}
          >
            <FitScreenIcon size={14} />
            <span className="hide-on-xs">Pas</span>
          </button>
          {onOpenKeys && (
            <button
              type="button"
              className="mini-btn icon-btn hide-on-xs"
              title="Pintasan keyboard"
              aria-label="Pintasan keyboard"
              onClick={onOpenKeys}
            >
              <KeyboardIcon size={14} />
            </button>
          )}
        </div>
      </div>
    </div>
  );
};
