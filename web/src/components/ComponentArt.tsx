import React from 'react';
import { CatalogComponent, CatalogPin, PlacedComponent, SimSnapshot } from '../types';

export function componentBoxSize(spec: CatalogComponent): { w: number; h: number } {
  return {
    w: Math.max(24, spec.width * spec.scale),
    h: Math.max(20, spec.height * spec.scale),
  };
}

export function getPinWorldPos(
  placed: PlacedComponent,
  spec: CatalogComponent,
  pin: CatalogPin,
): { x: number; y: number } {
  const { w, h } = componentBoxSize(spec);
  const lx = pin.x * spec.scale;
  const ly = pin.y * spec.scale;
  const cx = w / 2;
  const cy = h / 2;
  const dx = lx - cx;
  const dy = ly - cy;
  const rot = ((placed.rotation % 360) + 360) % 360;

  let rx = dx;
  let ry = dy;
  if (rot === 90) {
    rx = -dy;
    ry = dx;
  } else if (rot === 180) {
    rx = -dx;
    ry = -dy;
  } else if (rot === 270) {
    rx = dy;
    ry = -dx;
  }
  return {
    x: placed.x + cx + rx,
    y: placed.y + cy + ry,
  };
}

export function pinFill(kind: string): string {
  const k = kind.toUpperCase();
  if (k.includes('GND')) return '#475569';
  if (k.includes('POWER') || k.includes('VCC') || k.includes('ANODE')) return '#ef4444';
  if (k.includes('ANALOG')) return '#eab308';
  if (k.includes('PWM')) return '#38bdf8';
  return '#d97706';
}

interface ThumbProps {
  spec: CatalogComponent;
}

export const ComponentThumb: React.FC<ThumbProps> = ({ spec }) => {
  const { w, h } = componentBoxSize(spec);
  const padX = spec.id === 'UNO' || spec.id === 'MEGA' ? 12 : 6;
  const padY = 6;
  return (
    <svg
      className="comp-thumb-svg"
      viewBox={`${-padX} ${-padY} ${w + padX * 2} ${h + padY * 2}`}
      preserveAspectRatio="xMidYMid meet"
      aria-hidden="true"
    >
      {renderBodyArtwork(spec, w, h, '#ef4444', true)}
    </svg>
  );
};

interface DetailPreviewProps {
  spec: CatalogComponent;
  activePin?: string | null;
  onSelectPin?: (pin: CatalogPin | null) => void;
}

export const ComponentDetailPreview: React.FC<DetailPreviewProps> = ({
  spec,
  activePin,
  onSelectPin,
}) => {
  const { w, h } = componentBoxSize(spec);
  const padX = 22;
  const padY = 22;
  const isBreadboard = spec.id === 'BREADBOARD';

  return (
    <svg
      className="comp-detail-svg"
      viewBox={`${-padX} ${-padY} ${w + padX * 2} ${h + padY * 2}`}
      preserveAspectRatio="xMidYMid meet"
      role="img"
      aria-label={`Ilustrasi detail ${spec.name.id}`}
    >
      {renderBodyArtwork(spec, w, h, '#ef4444', false)}
      {!isBreadboard &&
        spec.pins.map((pin) => {
          const px = pin.x * spec.scale;
          const py = pin.y * spec.scale;
          const isActive = activePin === pin.name;
          return (
            <g
              key={pin.name}
              transform={`translate(${px}, ${py})`}
              style={{ cursor: onSelectPin ? 'pointer' : 'default' }}
              onPointerEnter={() => onSelectPin?.(pin)}
              onClick={() => onSelectPin?.(pin)}
            >
              <circle r={isActive ? 6.5 : 4.2} fill={isActive ? 'var(--accent)' : pinFill(pin.kind)} stroke="#0b0f17" strokeWidth={1.2} />
              {pin.label && (
                <text
                  x={0}
                  y={py < h * 0.25 ? 12 : py > h * 0.75 ? -9 : -8}
                  textAnchor="middle"
                  fontSize={8.5}
                  fontWeight={isActive ? 700 : 500}
                  fontFamily="JetBrains Mono, ui-monospace, monospace"
                  fill="var(--canvas-pin-label)"
                  pointerEvents="none"
                >
                  {pin.label}
                </text>
              )}
            </g>
          );
        })}
    </svg>
  );
};

interface Props {
  spec: CatalogComponent;
  placed: PlacedComponent;
  selected: boolean;
  wiringFrom: { uid: string; pin: string } | null;
  simState?: SimSnapshot | null;
  readOnly?: boolean;
  onBodyPointerDown: (e: React.PointerEvent) => void;
  onPinClick: (e: React.MouseEvent, pin: CatalogPin) => void;
  onHoverPin: (text: string | null) => void;
  onInteractProp?: (uid: string, key: string, value: string | number | boolean) => void;
}

export const ComponentNode: React.FC<Props> = ({
  spec,
  placed,
  selected,
  wiringFrom,
  simState,
  readOnly,
  onBodyPointerDown,
  onPinClick,
  onHoverPin,
  onInteractProp,
}) => {
  const { w, h } = componentBoxSize(spec);
  const rot = ((placed.rotation % 360) + 360) % 360;
  const cx = w / 2;
  const cy = h / 2;
  const ledColor = String(placed.props.color || '#ef4444');
  const isBreadboard = spec.id === 'BREADBOARD';

  return (
    <g
      transform={`translate(${placed.x}, ${placed.y}) rotate(${rot}, ${cx}, ${cy})`}
      className="canvas-comp"
      data-uid={placed.uid}
    >
      {selected && (
        <rect
          x={-5}
          y={-5}
          width={w + 10}
          height={h + 10}
          rx={6}
          fill="none"
          stroke="var(--accent)"
          strokeWidth={2}
          strokeDasharray="5 3"
        />
      )}

      <g onPointerDown={onBodyPointerDown} style={{ cursor: 'grab' }}>
        {renderBodyArtwork(
          spec,
          w,
          h,
          ledColor,
          false,
          spec.id === 'BARRIER_GATE' && typeof simState?.servoAngles?.[placed.uid] === 'number',
        )}
        {renderInteractiveAndSimOverlay(spec, placed, w, h, ledColor, simState ?? null, Boolean(readOnly), onInteractProp)}
      </g>

      {spec.pins.map((pin) => {
        const px = pin.x * spec.scale;
        const py = pin.y * spec.scale;
        const isSource =
          wiringFrom?.uid === placed.uid && wiringFrom?.pin === pin.name;
        const r = isBreadboard ? 2.4 : 4.2;

        return (
          <g
            key={pin.name}
            transform={`translate(${px}, ${py})`}
            style={{ cursor: 'crosshair' }}
            onClick={(e) => {
              e.stopPropagation();
              onPinClick(e, pin);
            }}
            onPointerEnter={() => {
              const v = simState?.pinVoltages?.[`${placed.uid}:${pin.name}`];
              const vTxt = typeof v === 'number' ? ` · ${v.toFixed(2)} V` : '';
              onHoverPin(`${spec.name.id} · Pin ${pin.label} (${pin.kind})${vTxt}`);
            }}
            onPointerLeave={() => onHoverPin(null)}
          >
            <circle r={isBreadboard ? 5 : 10} fill="transparent" />
            <circle
              r={isSource ? r + 2.5 : r}
              fill={isSource ? 'var(--accent)' : pinFill(pin.kind)}
              stroke="#0b0f17"
              strokeWidth={isBreadboard ? 0.6 : 1.2}
            />
            {!isBreadboard && pin.label && (
              <text
                x={0}
                y={py < h * 0.25 ? 12 : py > h * 0.75 ? -9 : -8}
                textAnchor="middle"
                fontSize={9}
                fontFamily="JetBrains Mono, ui-monospace, monospace"
                fill="var(--canvas-pin-label)"
                pointerEvents="none"
              >
                {pin.label}
              </text>
            )}
          </g>
        );
      })}
    </g>
  );
};

function renderInteractiveAndSimOverlay(
  spec: CatalogComponent,
  placed: PlacedComponent,
  w: number,
  h: number,
  ledColor: string,
  simState: SimSnapshot | null,
  readOnly: boolean,
  onInteractProp?: (uid: string, key: string, value: string | number | boolean) => void,
): React.ReactNode {
  const id = spec.id;

  if (id === 'UNO' || id === 'MEGA' || id === 'NANO') {
    if (!simState) return null;
    const onX = id === 'NANO' ? w * 0.28 : w * 0.76;
    const onY = id === 'NANO' ? h * 0.34 : h * 0.32;
    const lX = id === 'NANO' ? w * 0.28 : w * 0.76;
    const lY = id === 'NANO' ? h * 0.66 : h * 0.38;
    return (
      <>
        <circle cx={onX} cy={onY} r={8} fill="#22c55e" fillOpacity={0.35} pointerEvents="none" />
        <circle cx={onX} cy={onY} r={4} fill="#4ade80" pointerEvents="none" />
        {simState.pin13High && (
          <>
            <circle cx={lX} cy={lY} r={9} fill="#f59e0b" fillOpacity={0.45} pointerEvents="none" />
            <circle cx={lX} cy={lY} r={4.2} fill="#fde047" pointerEvents="none" />
          </>
        )}
      </>
    );
  }

  if (id === 'LED') {
    const b = simState?.ledStates?.[placed.uid]?.brightness ?? 0;
    if (b <= 0.02) return null;
    const r = Math.min(w, h) * 0.4;
    return (
      <>
        <circle
          cx={w / 2}
          cy={h * 0.45}
          r={r * (1.55 + b * 0.55)}
          fill={ledColor}
          fillOpacity={0.22 + b * 0.35}
          pointerEvents="none"
        />
        <circle
          cx={w / 2}
          cy={h * 0.45}
          r={r * 0.88}
          fill="#ffffff"
          fillOpacity={0.15 + b * 0.45}
          pointerEvents="none"
        />
      </>
    );
  }

  if (id === 'RGB_LED') {
    const st = simState?.ledStates?.[placed.uid];
    if (!st) return null;
    const rB = st.r ?? 0;
    const gB = st.g ?? 0;
    const bB = st.b ?? 0;
    if (rB <= 0.02 && gB <= 0.02 && bB <= 0.02) return null;
    const rgb = `rgb(${Math.round(rB * 255)}, ${Math.round(gB * 255)}, ${Math.round(bB * 255)})`;
    return (
      <circle
        cx={w * 0.5}
        cy={h * 0.42}
        r={Math.min(w, h) * 0.55}
        fill={rgb}
        fillOpacity={0.55}
        pointerEvents="none"
      />
    );
  }

  if (id === 'BUZZER') {
    if (!simState?.buzzerActive?.[placed.uid]) return null;
    const r = Math.min(w, h) * 0.52;
    return (
      <circle
        cx={w / 2}
        cy={h / 2}
        r={r}
        fill="none"
        stroke="#57c1ff"
        strokeWidth={2.5}
        strokeDasharray="6 4"
        pointerEvents="none"
      />
    );
  }

  if (id === 'BUTTON') {
    const pressed = Boolean(placed.props.pressed);
    const capR = Math.min(w, h) * 0.28;
    return (
      <circle
        cx={w / 2}
        cy={h / 2}
        r={capR}
        fill={pressed ? 'var(--accent)' : '#1e293b'}
        fillOpacity={pressed ? 0.9 : 0.35}
        stroke={pressed ? '#ffffff' : '#94a3b8'}
        strokeWidth={pressed ? 2.2 : 1.2}
        style={{ cursor: readOnly ? 'default' : 'pointer' }}
        onPointerDown={(e) => {
          if (readOnly) return;
          e.stopPropagation();
          onInteractProp?.(placed.uid, 'pressed', true);
        }}
        onPointerUp={(e) => {
          if (readOnly) return;
          e.stopPropagation();
          onInteractProp?.(placed.uid, 'pressed', false);
        }}
        onPointerLeave={() => {
          if (pressed && !readOnly) onInteractProp?.(placed.uid, 'pressed', false);
        }}
      />
    );
  }

  if (id === 'SLIDE_SWITCH') {
    const pos = Number(placed.props.position ?? 0) >= 0.5 ? 1 : 0;
    const knobX = pos === 1 ? w * 0.52 : w * 0.2;
    return (
      <g
        style={{ cursor: readOnly ? 'default' : 'pointer' }}
        onPointerDown={(e) => {
          if (readOnly) return;
          e.stopPropagation();
          onInteractProp?.(placed.uid, 'position', pos === 1 ? 0 : 1);
        }}
      >
        <rect x={w * 0.15} y={h * 0.26} width={w * 0.7} height={h * 0.28} rx={2} fill="#1e293b" />
        <rect x={knobX} y={h * 0.28} width={w * 0.28} height={h * 0.24} rx={2} fill={pos === 1 ? 'var(--accent)' : '#e2e8f0'} />
      </g>
    );
  }

  if (id === 'POT') {
    const knob = Math.min(1, Math.max(0, Number(placed.props.knob ?? 0.5)));
    const angle = (-135 + knob * 270) * (Math.PI / 180);
    const cx = w / 2;
    const cy = h * 0.46;
    const r = Math.min(w, h) * 0.24;
    const x2 = cx + Math.sin(angle) * r;
    const y2 = cy - Math.cos(angle) * r;
    return (
      <g pointerEvents="none">
        <circle cx={cx} cy={cy} r={Math.min(w, h) * 0.25} fill="#0f172a" />
        <line x1={cx} y1={cy} x2={x2} y2={y2} stroke="#f8fafc" strokeWidth={3} strokeLinecap="round" />
      </g>
    );
  }

  if (id === 'LCD1602') {
    const lcd = simState?.lcdDisplays?.[placed.uid];
    if (!lcd) return null;
    const bg = lcd.backlight ? '#65c445' : '#2a4a24';
    const fg = lcd.backlight ? '#0e2408' : '#7ea86f';
    return (
      <g pointerEvents="none">
        <rect x={w * 0.1} y={h * 0.19} width={w * 0.8} height={h * 0.62} rx={3} fill={bg} />
        <text
          x={w * 0.14}
          y={h * 0.42}
          fontSize={Math.max(11, h * 0.135)}
          fontFamily="JetBrains Mono, ui-monospace, monospace"
          fontWeight={600}
          fill={fg}
          xmlSpace="preserve"
        >
          {lcd.lines[0].slice(0, 16)}
        </text>
        <text
          x={w * 0.14}
          y={h * 0.68}
          fontSize={Math.max(11, h * 0.135)}
          fontFamily="JetBrains Mono, ui-monospace, monospace"
          fontWeight={600}
          fill={fg}
          xmlSpace="preserve"
        >
          {lcd.lines[1].slice(0, 16)}
        </text>
      </g>
    );
  }

  if (id === 'OLED_SSD1306') {
    const oled = simState?.oledDisplays?.[placed.uid];
    if (!oled) return null;
    return (
      <OledScreenOverlay
        x={w * 0.09}
        y={h * 0.22}
        width={w * 0.82}
        height={h * 0.66}
        on={oled.on}
        inverted={oled.inverted}
        fbBase64={oled.fbBase64}
      />
    );
  }

  if (id === 'SERVO') {
    const deg = simState?.servoAngles?.[placed.uid];
    if (typeof deg !== 'number') return null;
    const pivotX = w * 0.5;
    const pivotY = h * 0.34;
    const rotDeg = deg - 90;
    return (
      <g pointerEvents="none">
        <rect x={w * 0.32} y={h * 0.06} width={w * 0.36} height={h * 0.36} fill="#1e40af" />
        <g transform={`rotate(${rotDeg}, ${pivotX}, ${pivotY})`}>
          <rect x={w * 0.39} y={h * 0.03} width={w * 0.22} height={h * 0.36} rx={8} fill="#f8fafc" stroke="#475569" strokeWidth={1.5} />
          <circle cx={pivotX} cy={pivotY - h * 0.22} r={2.5} fill="#2563eb" />
        </g>
        <circle cx={pivotX} cy={pivotY} r={w * 0.12} fill="#e2e8f0" stroke="#64748b" strokeWidth={1.2} />
        <text x={w / 2} y={h * 0.84} textAnchor="middle" fontSize={10} fontFamily="JetBrains Mono, monospace" fill="#dbeafe">
          {Math.round(deg)}°
        </text>
      </g>
    );
  }

  if (id === 'BARRIER_GATE') {
    const deg = simState?.servoAngles?.[placed.uid];
    if (typeof deg !== 'number') return null;
    const clamped = Math.max(0, Math.min(90, deg));
    const pivotX = w * 0.19;
    const pivotY = h * 0.48 + 7;
    const ledV = simState?.pinVoltages?.[`${placed.uid}:led`] ?? 0;
    const gateOpen = clamped >= 45 || ledV >= 2.0;
    return (
      <g pointerEvents="none">
        <circle cx={w * 0.19} cy={h * 0.44} r={7} fill={gateOpen ? '#22c55e' : '#ef4444'} />
        <g transform={`rotate(${-clamped}, ${pivotX}, ${pivotY})`}>
          <rect x={w * 0.18} y={h * 0.48} width={w * 0.76} height={14} rx={4} fill="#f8fafc" stroke="#94a3b8" strokeWidth={1.5} />
          {[0.28, 0.44, 0.6, 0.76].map((rx, i) => (
            <rect key={i} x={w * rx} y={h * 0.48} width={w * 0.08} height={14} fill="#ef4444" />
          ))}
        </g>
        <circle cx={pivotX} cy={pivotY} r={6} fill="#334155" stroke="#94a3b8" strokeWidth={1.2} />
        <text x={w * 0.19} y={h * 0.82} textAnchor="middle" fontSize={10} fontFamily="JetBrains Mono, monospace" fontWeight={700} fill="#1e293b">
          {Math.round(clamped)}°
        </text>
      </g>
    );
  }

  if (id === 'TRAFFIC_LIGHT') {
    const tl = simState?.trafficLights?.[placed.uid];
    if (!tl) return null;
    const [r, y, g] = tl;
    return (
      <g pointerEvents="none">
        <circle cx={w / 2} cy={h * 0.2} r={w * 0.23} fill="#ef4444" fillOpacity={0.18 + r * 0.82} stroke={r > 0.2 ? '#fca5a5' : '#450a0a'} strokeWidth={r > 0.2 ? 3 : 2} />
        <circle cx={w / 2} cy={h * 0.45} r={w * 0.23} fill="#eab308" fillOpacity={0.18 + y * 0.82} stroke={y > 0.2 ? '#fef08a' : '#422006'} strokeWidth={y > 0.2 ? 3 : 2} />
        <circle cx={w / 2} cy={h * 0.7} r={w * 0.23} fill="#22c55e" fillOpacity={0.18 + g * 0.82} stroke={g > 0.2 ? '#86efac' : '#052e16'} strokeWidth={g > 0.2 ? 3 : 2} />
      </g>
    );
  }

  if (id === 'DCMOTOR') {
    const spd = simState?.motorSpeeds?.[placed.uid] ?? 0;
    if (Math.abs(spd) < 0.05) return null;
    const label = spd > 0 ? `CW ${Math.round(spd * 100)}%` : `CCW ${Math.round(Math.abs(spd) * 100)}%`;
    return (
      <g pointerEvents="none">
        <circle cx={w / 2} cy={h / 2} r={Math.min(w, h) * 0.34} fill="none" stroke={spd > 0 ? '#3fb950' : '#57c1ff'} strokeWidth={2.5} strokeDasharray="8 5" />
        <text x={w / 2} y={h - 6} textAnchor="middle" fontSize={10} fontFamily="JetBrains Mono, monospace" fontWeight={600} fill="#f8fafc">
          {label}
        </text>
      </g>
    );
  }

  if (id === 'RELAY') {
    const on = Boolean(simState?.relayStates?.[placed.uid]);
    return (
      <circle
        cx={w * 0.82}
        cy={h * 0.2}
        r={5}
        fill={on ? '#22c55e' : '#1e293b'}
        stroke={on ? '#bbf7d0' : '#475569'}
        strokeWidth={1.4}
        pointerEvents="none"
      />
    );
  }

  if (id === 'MULTIMETER') {
    const v = simState?.multimeterVolts?.[placed.uid];
    const display = typeof v === 'number' ? `${v.toFixed(2)} V` : '0.00 V';
    return (
      <g pointerEvents="none">
        <rect x={w * 0.16} y={h * 0.12} width={w * 0.68} height={h * 0.22} rx={6} fill="#cbd5e1" stroke="#475569" strokeWidth={1.5} />
        <text x={w * 0.78} y={h * 0.27} textAnchor="end" fontSize={Math.max(14, h * 0.09)} fontWeight={700} fontFamily="JetBrains Mono, monospace" fill="#0f172a">
          {display}
        </text>
      </g>
    );
  }

  if (id === 'HCSR04') {
    const dist = Math.round(Number(placed.props.distance ?? 42));
    return (
      <text x={w / 2} y={h * 0.88} textAnchor="middle" fontSize={10} fontFamily="JetBrains Mono, monospace" fontWeight={600} fill="#dbeafe" pointerEvents="none">
        {dist} cm
      </text>
    );
  }

  if (id === 'DIP_SWITCH') {
    return (
      <g>
        {[0, 1, 2, 3].map((i) => {
          const on = Boolean(placed.props[`sw${i + 1}`]);
          return (
            <g
              key={i}
              style={{ cursor: readOnly ? 'default' : 'pointer' }}
              onPointerDown={(e) => {
                if (readOnly) return;
                e.stopPropagation();
                onInteractProp?.(placed.uid, `sw${i + 1}`, !on);
              }}
            >
              <rect x={w * (0.12 + i * 0.21)} y={h * 0.28} width={w * 0.13} height={h * 0.44} rx={1.5} fill="#7f1d1d" />
              <rect x={w * (0.12 + i * 0.21)} y={h * (on ? 0.29 : 0.5)} width={w * 0.13} height={h * 0.21} rx={1} fill={on ? '#bbf7d0' : '#f8fafc'} />
            </g>
          );
        })}
      </g>
    );
  }

  if (id === 'PIR' && Boolean(placed.props.motion)) {
    return <circle cx={w / 2} cy={h * 0.42} r={Math.min(w, h) * 0.34} fill="#22c55e" fillOpacity={0.25} stroke="#22c55e" strokeWidth={2} pointerEvents="none" />;
  }

  if (id === 'IR_SENSOR' && Boolean(placed.props.detected)) {
    return <circle cx={w * 0.72} cy={h * 0.5} r={5} fill="#22c55e" stroke="#bbf7d0" strokeWidth={1.2} pointerEvents="none" />;
  }

  return null;
}

const OledScreenOverlay: React.FC<{
  x: number;
  y: number;
  width: number;
  height: number;
  on: boolean;
  inverted: boolean;
  fbBase64: string;
}> = ({ x, y, width, height, on, inverted, fbBase64 }) => {
  const canvasRef = React.useRef<HTMLCanvasElement | null>(null);

  React.useEffect(() => {
    const cvs = canvasRef.current;
    if (!cvs) return;
    const ctx = cvs.getContext('2d');
    if (!ctx) return;
    const img = ctx.createImageData(128, 64);
    const d = img.data;
    if (!on || !fbBase64) {
      for (let i = 0; i < d.length; i += 4) {
        d[i] = 5; d[i + 1] = 8; d[i + 2] = 15; d[i + 3] = 255;
      }
      ctx.putImageData(img, 0, 0);
      return;
    }
    const bin = atob(fbBase64);
    for (let page = 0; page < 8; page++) {
      for (let col = 0; col < 128; col++) {
        const byte = bin.charCodeAt(page * 128 + col) || 0;
        for (let bit = 0; bit < 8; bit++) {
          const py = page * 8 + bit;
          const lit = (((byte >> bit) & 1) === 1) !== inverted;
          const idx = (py * 128 + col) * 4;
          if (lit) {
            if (py < 16) {
              d[idx] = 250; d[idx + 1] = 204; d[idx + 2] = 21; // dual-zone yellow header
            } else {
              d[idx] = 56; d[idx + 1] = 189; d[idx + 2] = 248; // cyan body
            }
          } else {
            d[idx] = 5; d[idx + 1] = 8; d[idx + 2] = 15;
          }
          d[idx + 3] = 255;
        }
      }
    }
    ctx.putImageData(img, 0, 0);
  }, [on, inverted, fbBase64]);

  return (
    <foreignObject x={x} y={y} width={width} height={height} pointerEvents="none">
      <canvas
        ref={canvasRef}
        width={128}
        height={64}
        style={{ width: '100%', height: '100%', imageRendering: 'pixelated', display: 'block', borderRadius: 2 }}
      />
    </foreignObject>
  );
};

function renderBodyArtwork(
  spec: CatalogComponent,
  w: number,
  h: number,
  ledColor: string,
  thumb: boolean,
  hideDynamicArm = false,
): React.ReactNode {
  const id = spec.id;

  if (id === 'UNO' || id === 'MEGA' || id === 'NANO' || id === 'NODEMCU') {
    const isNode = id === 'NODEMCU';
    const isNano = id === 'NANO';
    const pcb = isNode ? '#141923' : '#0a6573';
    const stroke = isNode ? '#3b485e' : '#18a3b8';
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={8} fill={pcb} stroke={stroke} strokeWidth={2} />
        {/* USB port */}
        <rect
          x={isNode ? w * 0.34 : -8}
          y={isNode ? -5 : isNano ? h * 0.3 : h * 0.14}
          width={isNode ? w * 0.32 : w * 0.12}
          height={isNode ? h * 0.09 : isNano ? h * 0.4 : h * 0.18}
          rx={3}
          fill="#cbd5e1"
          stroke="#475569"
          strokeWidth={1.5}
        />
        {/* Barrel jack on UNO/MEGA */}
        {(id === 'UNO' || id === 'MEGA') && (
          <rect
            x={-6}
            y={h * 0.7}
            width={w * 0.14}
            height={h * 0.18}
            rx={3}
            fill="#1e293b"
            stroke="#475569"
            strokeWidth={1.5}
          />
        )}
        {/* Pin header strips */}
        {isNode ? (
          <>
            <rect x={6} y={h * 0.1} width={16} height={h * 0.8} rx={2} fill="#0b0f17" />
            <rect x={w - 22} y={h * 0.1} width={16} height={h * 0.8} rx={2} fill="#0b0f17" />
            {/* ESP-12F RF metal shield */}
            <rect x={w * 0.24} y={h * 0.22} width={w * 0.52} height={h * 0.36} rx={4} fill="#cbd5e1" stroke="#64748b" strokeWidth={1.5} />
            <path d={`M ${w * 0.32} ${h * 0.14} h ${w * 0.36} v ${h * 0.05} h -${w * 0.24}`} fill="none" stroke="#eab308" strokeWidth={2.5} />
          </>
        ) : (
          <>
            <rect x={w * 0.18} y={6} width={w * 0.74} height={isNano ? 14 : 18} rx={2} fill="#0f172a" />
            <rect x={w * 0.18} y={h - (isNano ? 20 : 24)} width={w * 0.74} height={isNano ? 14 : 18} rx={2} fill="#0f172a" />
            {id === 'MEGA' && (
              <rect x={w - 26} y={h * 0.14} width={18} height={h * 0.72} rx={2} fill="#0f172a" />
            )}
            {/* MCU IC */}
            <rect
              x={isNano ? w * 0.42 : w * 0.38}
              y={isNano ? h * 0.32 : h * 0.46}
              width={isNano ? w * 0.18 : w * 0.32}
              height={isNano ? h * 0.36 : h * 0.18}
              rx={3}
              fill="#1e293b"
              stroke="#64748b"
              strokeWidth={1.2}
            />
            {/* Reset button */}
            <circle cx={w * 0.18} cy={h * 0.46} r={Math.min(w, h) * 0.045} fill="#e2e8f0" stroke="#ef4444" strokeWidth={1.5} />
            {/* Crystal & status LEDs */}
            {!thumb && (
              <>
                <rect x={w * 0.26} y={h * 0.34} width={w * 0.08} height={h * 0.05} rx={4} fill="#cbd5e1" />
                <circle cx={w * 0.76} cy={h * 0.32} r={4} fill="#22c55e" />
                <circle cx={w * 0.76} cy={h * 0.38} r={4} fill="#f59e0b" />
              </>
            )}
          </>
        )}
        <text
          x={w * 0.54}
          y={isNode ? h * 0.76 : isNano ? h * 0.56 : h * 0.36}
          textAnchor="middle"
          fontSize={Math.max(12, Math.min(22, w * 0.055))}
          fontWeight={700}
          fontFamily="Inter, system-ui, sans-serif"
          fill="#e2f1f4"
        >
          {id}
        </text>
      </>
    );
  }

  if (id === 'BREADBOARD') {
    const holeCols = thumb ? 10 : 28;
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#f8fafc" stroke="#cbd5e1" strokeWidth={2} />
        <line x1={16} y1={14} x2={w - 16} y2={14} stroke="#ef4444" strokeWidth={2.5} />
        <line x1={16} y1={34} x2={w - 16} y2={34} stroke="#2563eb" strokeWidth={2.5} />
        <line x1={16} y1={h - 34} x2={w - 16} y2={h - 34} stroke="#2563eb" strokeWidth={2.5} />
        <line x1={16} y1={h - 14} x2={w - 16} y2={h - 14} stroke="#ef4444" strokeWidth={2.5} />
        <rect x={12} y={h / 2 - 7} width={w - 24} height={14} rx={2} fill="#e2e8f0" />
        {Array.from({ length: holeCols }).map((_, i) => {
          const x = 22 + (i * (w - 44)) / Math.max(1, holeCols - 1);
          return (
            <g key={i} fill="#334155">
              <rect x={x - 1.5} y={22} width={3} height={3} rx={0.5} />
              <rect x={x - 1.5} y={h * 0.34} width={3} height={3} rx={0.5} />
              <rect x={x - 1.5} y={h * 0.64} width={3} height={3} rx={0.5} />
              <rect x={x - 1.5} y={h - 25} width={3} height={3} rx={0.5} />
            </g>
          );
        })}
      </>
    );
  }

  if (id === 'RESISTOR' || id === 'RESISTOR10K') {
    const is10k = id === 'RESISTOR10K';
    return (
      <>
        <line x1={w / 2} y1={0} x2={w / 2} y2={h} stroke="#94a3b8" strokeWidth={3.5} />
        <rect
          x={w * 0.22}
          y={h * 0.18}
          width={w * 0.56}
          height={h * 0.64}
          rx={6}
          fill={is10k ? '#60a5fa' : '#e7c697'}
          stroke={is10k ? '#1d4ed8' : '#92400e'}
          strokeWidth={1.4}
        />
        <rect x={w * 0.22} y={h * 0.28} width={w * 0.56} height={5} fill={is10k ? '#78350f' : '#dc2626'} />
        <rect x={w * 0.22} y={h * 0.42} width={w * 0.56} height={5} fill={is10k ? '#0f172a' : '#dc2626'} />
        <rect x={w * 0.22} y={h * 0.56} width={w * 0.56} height={5} fill={is10k ? '#f97316' : '#78350f'} />
        <rect x={w * 0.22} y={h * 0.7} width={w * 0.56} height={4} fill="#eab308" />
      </>
    );
  }

  if (id === 'DIODE') {
    return (
      <>
        <line x1={w / 2} y1={0} x2={w / 2} y2={h} stroke="#94a3b8" strokeWidth={3.5} />
        <rect x={w * 0.22} y={h * 0.2} width={w * 0.56} height={h * 0.6} rx={4} fill="#1e293b" stroke="#475569" strokeWidth={1.4} />
        <rect x={w * 0.22} y={h * 0.65} width={w * 0.56} height={7} fill="#cbd5e1" />
      </>
    );
  }

  if (id === 'LED') {
    return (
      <>
        <line x1={w * 0.31} y1={h * 0.5} x2={w * 0.31} y2={h + 6} stroke="#94a3b8" strokeWidth={2.5} />
        <line x1={w * 0.69} y1={h * 0.5} x2={w * 0.69} y2={h + 4} stroke="#94a3b8" strokeWidth={2.5} />
        <circle cx={w / 2} cy={h * 0.45} r={Math.min(w, h) * 0.4} fill={ledColor} fillOpacity={0.92} stroke="#ffffff" strokeOpacity={0.45} strokeWidth={1.5} />
        <circle cx={w * 0.42} cy={h * 0.34} r={Math.min(w, h) * 0.12} fill="#ffffff" fillOpacity={0.45} />
      </>
    );
  }

  if (id === 'RGB_LED') {
    return (
      <>
        {[0.125, 0.375, 0.625, 0.875].map((rx, i) => (
          <line key={i} x1={w * rx} y1={h * 0.55} x2={w * rx} y2={h} stroke="#94a3b8" strokeWidth={2.5} />
        ))}
        <circle cx={w * 0.5} cy={h * 0.42} r={Math.min(w, h) * 0.4} fill="#e2e8f0" stroke="#64748b" strokeWidth={1.5} />
        <circle cx={w * 0.41} cy={h * 0.43} r={5} fill="#ef4444" />
        <circle cx={w * 0.5} cy={h * 0.35} r={5} fill="#22c55e" />
        <circle cx={w * 0.59} cy={h * 0.43} r={5} fill="#3b82f6" />
      </>
    );
  }

  if (id === 'BUTTON') {
    return (
      <>
        <rect x={4} y={4} width={w - 8} height={h - 8} rx={7} fill="#334155" stroke="#94a3b8" strokeWidth={1.8} />
        <circle cx={14} cy={14} r={3.5} fill="#94a3b8" />
        <circle cx={w - 14} cy={14} r={3.5} fill="#94a3b8" />
        <circle cx={14} cy={h - 14} r={3.5} fill="#94a3b8" />
        <circle cx={w - 14} cy={h - 14} r={3.5} fill="#94a3b8" />
        <circle cx={w / 2} cy={h / 2} r={Math.min(w, h) * 0.28} fill="#0f172a" stroke="#64748b" strokeWidth={2} />
      </>
    );
  }

  if (id === 'BUZZER') {
    return (
      <>
        <circle cx={w / 2} cy={h / 2} r={Math.min(w, h) * 0.46} fill="#18181b" stroke="#52525b" strokeWidth={2} />
        <circle cx={w / 2} cy={h / 2} r={Math.min(w, h) * 0.36} fill="#27272a" />
        <circle cx={w / 2} cy={h / 2} r={Math.min(w, h) * 0.12} fill="#09090b" stroke="#71717a" strokeWidth={1.5} />
        <text x={w * 0.24} y={h * 0.35} fontSize={12} fontWeight={700} fill="#ef4444" textAnchor="middle">+</text>
      </>
    );
  }

  if (id === 'POT') {
    const r = Math.min(w, h) * 0.36;
    return (
      <>
        <rect x={w * 0.12} y={h * 0.24} width={w * 0.76} height={h * 0.56} rx={6} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.8} />
        <rect x={w * 0.22} y={h * 0.78} width={6} height={h * 0.22} fill="#94a3b8" />
        <rect x={w * 0.47} y={h * 0.78} width={6} height={h * 0.22} fill="#94a3b8" />
        <rect x={w * 0.72} y={h * 0.78} width={6} height={h * 0.22} fill="#94a3b8" />
        <circle cx={w / 2} cy={h * 0.46} r={r} fill="#cbd5e1" stroke="#475569" strokeWidth={2} />
        <circle cx={w / 2} cy={h * 0.46} r={r * 0.7} fill="#0f172a" />
        <line x1={w / 2} y1={h * 0.46} x2={w * 0.65} y2={h * 0.28} stroke="#f8fafc" strokeWidth={3} strokeLinecap="round" />
      </>
    );
  }

  if (id === 'LDR') {
    return (
      <>
        <line x1={w * 0.31} y1={h * 0.5} x2={w * 0.31} y2={h + 6} stroke="#94a3b8" strokeWidth={2.5} />
        <line x1={w * 0.69} y1={h * 0.5} x2={w * 0.69} y2={h + 6} stroke="#94a3b8" strokeWidth={2.5} />
        <ellipse cx={w / 2} cy={h * 0.45} rx={w * 0.42} ry={h * 0.38} fill="#fde68a" stroke="#b45309" strokeWidth={1.8} />
        <path
          d={`M ${w * 0.25} ${h * 0.34} h ${w * 0.5} l -${w * 0.5} ${h * 0.12} h ${w * 0.5} l -${w * 0.5} ${h * 0.12} h ${w * 0.5}`}
          fill="none"
          stroke="#dc2626"
          strokeWidth={2}
        />
      </>
    );
  }

  if (id === 'SERVO') {
    return (
      <>
        <rect x={0} y={h * 0.25} width={w} height={h * 0.65} rx={6} fill="#2563eb" stroke="#60a5fa" strokeWidth={1.8} />
        <rect x={w * 0.1} y={h * 0.18} width={w * 0.8} height={h * 0.14} rx={4} fill="#1d4ed8" />
        <circle cx={w * 0.5} cy={h * 0.34} r={w * 0.34} fill="#1e40af" stroke="#93c5fd" strokeWidth={1.5} />
        {/* White servo horn */}
        <rect x={w * 0.36} y={h * 0.08} width={w * 0.28} height={h * 0.32} rx={10} fill="#f8fafc" stroke="#94a3b8" strokeWidth={1.5} />
        <circle cx={w * 0.5} cy={h * 0.34} r={w * 0.12} fill="#e2e8f0" stroke="#64748b" strokeWidth={1.2} />
        <text x={w / 2} y={h * 0.72} textAnchor="middle" fontSize={12} fontWeight={600} fill="#eff6ff">SG90</text>
      </>
    );
  }

  if (id === 'LCD1602') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={8} fill="#166534" stroke="#22c55e" strokeWidth={1.8} />
        <rect x={w * 0.06} y={h * 0.12} width={w * 0.88} height={h * 0.76} rx={4} fill="#0f172a" stroke="#475569" strokeWidth={1.8} />
        <rect x={w * 0.1} y={h * 0.19} width={w * 0.8} height={h * 0.62} rx={3} fill="#4d9f36" />
        {/* Two rows of LCD character blocks */}
        <rect x={w * 0.14} y={h * 0.28} width={w * 0.72} height={h * 0.16} rx={2} fill="#2e6f1e" fillOpacity={0.45} />
        <rect x={w * 0.14} y={h * 0.54} width={w * 0.72} height={h * 0.16} rx={2} fill="#2e6f1e" fillOpacity={0.45} />
        <text x={w * 0.5} y={h * 0.41} textAnchor="middle" fontSize={Math.max(12, h * 0.12)} fontFamily="JetBrains Mono, monospace" fill="#ecfccb">
          LCD 16x2 I2C
        </text>
      </>
    );
  }

  if (id === 'OLED_SSD1306') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#1e3a8a" stroke="#3b82f6" strokeWidth={1.8} />
        <rect x={w * 0.06} y={h * 0.18} width={w * 0.88} height={h * 0.74} rx={3} fill="#05080f" stroke="#475569" strokeWidth={1.5} />
        <rect x={w * 0.12} y={h * 0.25} width={w * 0.76} height={h * 0.14} rx={2} fill="#f59e0b" fillOpacity={0.25} />
        <rect x={w * 0.12} y={h * 0.44} width={w * 0.76} height={h * 0.4} rx={2} fill="#38bdf8" fillOpacity={0.18} />
        <text x={w / 2} y={h * 0.68} textAnchor="middle" fontSize={12} fontFamily="JetBrains Mono, monospace" fill="#7dd3fc">
          OLED 0.96&quot;
        </text>
      </>
    );
  }

  if (id === 'TM1637') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#18181b" stroke="#52525b" strokeWidth={1.8} />
        <rect x={w * 0.08} y={h * 0.14} width={w * 0.84} height={h * 0.72} rx={4} fill="#09090b" stroke="#3f3f46" strokeWidth={1.2} />
        {[0, 1, 2, 3].map((d) => {
          const dx = w * (0.14 + d * 0.19);
          return (
            <g key={d} stroke="#ef4444" strokeWidth={2.8} strokeLinecap="round" opacity={0.85}>
              <line x1={dx} y1={h * 0.26} x2={dx + 24} y2={h * 0.26} />
              <line x1={dx} y1={h * 0.5} x2={dx + 24} y2={h * 0.5} />
              <line x1={dx} y1={h * 0.74} x2={dx + 24} y2={h * 0.74} />
              <line x1={dx} y1={h * 0.28} x2={dx} y2={h * 0.72} />
              <line x1={dx + 24} y1={h * 0.28} x2={dx + 24} y2={h * 0.72} />
            </g>
          );
        })}
        <circle cx={w * 0.5} cy={h * 0.42} r={2.5} fill="#ef4444" />
        <circle cx={w * 0.5} cy={h * 0.58} r={2.5} fill="#ef4444" />
      </>
    );
  }

  if (id === 'HCSR04') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.8} />
        <circle cx={w * 0.25} cy={h * 0.48} r={h * 0.34} fill="#e2e8f0" stroke="#475569" strokeWidth={2.2} />
        <circle cx={w * 0.25} cy={h * 0.48} r={h * 0.22} fill="#1e293b" />
        <circle cx={w * 0.75} cy={h * 0.48} r={h * 0.34} fill="#e2e8f0" stroke="#475569" strokeWidth={2.2} />
        <circle cx={w * 0.75} cy={h * 0.48} r={h * 0.22} fill="#1e293b" />
        <rect x={w * 0.44} y={h * 0.08} width={w * 0.12} height={h * 0.12} rx={3} fill="#cbd5e1" />
        <text x={w * 0.5} y={h * 0.55} textAnchor="middle" fontSize={11} fontWeight={600} fill="#eff6ff">SR04</text>
      </>
    );
  }

  if (id === 'L298N') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={8} fill="#991b1b" stroke="#ef4444" strokeWidth={2} />
        {/* Black heatsink */}
        <rect x={w * 0.3} y={h * 0.16} width={w * 0.4} height={h * 0.38} rx={3} fill="#18181b" stroke="#52525b" strokeWidth={1.5} />
        {[0.36, 0.44, 0.52, 0.6].map((rx, i) => (
          <line key={i} x1={w * rx} y1={h * 0.18} x2={w * rx} y2={h * 0.52} stroke="#3f3f46" strokeWidth={3} />
        ))}
        {/* Blue screw terminals */}
        <rect x={6} y={h * 0.42} width={22} height={h * 0.28} rx={3} fill="#2563eb" />
        <rect x={w - 28} y={h * 0.42} width={22} height={h * 0.28} rx={3} fill="#2563eb" />
        <rect x={w * 0.12} y={h - 28} width={w * 0.3} height={22} rx={3} fill="#2563eb" />
        <text x={w * 0.5} y={h * 0.72} textAnchor="middle" fontSize={13} fontWeight={700} fill="#fee2e2">L298N</text>
      </>
    );
  }

  if (id === 'DCMOTOR') {
    return (
      <>
        <rect x={w * 0.08} y={h * 0.2} width={w * 0.68} height={h * 0.6} rx={10} fill="#eab308" stroke="#ca8a04" strokeWidth={2} />
        <rect x={w * 0.72} y={h * 0.28} width={w * 0.12} height={h * 0.44} rx={3} fill="#cbd5e1" stroke="#64748b" strokeWidth={1.5} />
        <rect x={w * 0.84} y={h * 0.44} width={w * 0.14} height={h * 0.12} rx={2} fill="#94a3b8" />
        <circle cx={w * 0.34} cy={h * 0.5} r={h * 0.18} fill="#fef08a" stroke="#a16207" strokeWidth={1.5} />
        <text x={w * 0.54} y={h * 0.54} textAnchor="middle" fontSize={12} fontWeight={700} fill="#422006">DC</text>
      </>
    );
  }

  if (id === 'BATTERY18650') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={10} fill="#18181b" stroke="#52525b" strokeWidth={2} />
        <rect x={w * 0.08} y={h * 0.14} width={w * 0.76} height={h * 0.3} rx={10} fill="#7e22ce" stroke="#c084fc" strokeWidth={1.5} />
        <rect x={w * 0.08} y={h * 0.56} width={w * 0.76} height={h * 0.3} rx={10} fill="#7e22ce" stroke="#c084fc" strokeWidth={1.5} />
        <rect x={w * 0.84} y={h * 0.22} width={w * 0.07} height={h * 0.14} rx={2} fill="#cbd5e1" />
        <rect x={w * 0.84} y={h * 0.64} width={w * 0.07} height={h * 0.14} rx={2} fill="#cbd5e1" />
        <text x={w * 0.46} y={h * 0.32} textAnchor="middle" fontSize={15} fontWeight={700} fill="#f3e8ff">18650 3.7V</text>
        <text x={w * 0.46} y={h * 0.74} textAnchor="middle" fontSize={15} fontWeight={700} fill="#f3e8ff">18650 3.7V</text>
      </>
    );
  }

  if (id === 'LM2596') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.8} />
        {/* Toroidal coil */}
        <rect x={w * 0.35} y={h * 0.22} width={w * 0.28} height={h * 0.56} rx={6} fill="#18181b" stroke="#94a3b8" strokeWidth={1.8} />
        {/* Electrolytic caps */}
        <circle cx={w * 0.2} cy={h * 0.5} r={h * 0.24} fill="#334155" stroke="#cbd5e1" strokeWidth={2} />
        <circle cx={w * 0.8} cy={h * 0.5} r={h * 0.24} fill="#334155" stroke="#cbd5e1" strokeWidth={2} />
        {/* Trimpot */}
        <rect x={w * 0.66} y={h * 0.14} width={22} height={18} rx={2} fill="#2563eb" stroke="#93c5fd" strokeWidth={1} />
        <circle cx={w * 0.66 + 16} cy={h * 0.14 + 9} r={4} fill="#eab308" />
        <text x={w * 0.49} y={h * 0.54} textAnchor="middle" fontSize={12} fontWeight={700} fill="#e2e8f0">330</text>
      </>
    );
  }

  if (id === 'SLIDE_SWITCH') {
    return (
      <>
        <rect x={0} y={h * 0.12} width={w} height={h * 0.56} rx={4} fill="#94a3b8" stroke="#475569" strokeWidth={1.5} />
        <rect x={w * 0.15} y={h * 0.26} width={w * 0.7} height={h * 0.28} rx={2} fill="#1e293b" />
        <rect x={w * 0.2} y={h * 0.28} width={w * 0.28} height={h * 0.24} rx={2} fill="#e2e8f0" />
      </>
    );
  }

  if (id === 'RELAY') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#15803d" stroke="#22c55e" strokeWidth={1.8} />
        {/* Iconic blue relay cube */}
        <rect x={w * 0.26} y={h * 0.16} width={w * 0.46} height={h * 0.68} rx={4} fill="#0284c7" stroke="#38bdf8" strokeWidth={1.5} />
        <rect x={w - 30} y={h * 0.14} width={22} height={h * 0.72} rx={3} fill="#166534" stroke="#86efac" strokeWidth={1} />
        <circle cx={w * 0.15} cy={h * 0.25} r={5} fill="#ef4444" />
        <text x={w * 0.49} y={h * 0.54} textAnchor="middle" fontSize={12} fontWeight={700} fill="#e0f2fe">5V RELAY</text>
      </>
    );
  }

  if (id === 'RTC_DS3231') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#1e3a8a" stroke="#3b82f6" strokeWidth={1.8} />
        <circle cx={w * 0.62} cy={h * 0.5} r={h * 0.34} fill="#cbd5e1" stroke="#64748b" strokeWidth={2} />
        <circle cx={w * 0.62} cy={h * 0.5} r={h * 0.24} fill="#e2e8f0" />
        <rect x={w * 0.2} y={h * 0.24} width={w * 0.2} height={h * 0.52} rx={2} fill="#0f172a" />
        <text x={w * 0.62} y={h * 0.54} textAnchor="middle" fontSize={12} fontWeight={600} fill="#334155">CR2032</text>
      </>
    );
  }

  if (id === 'KEYPAD4X4') {
    const keys = ['1', '2', '3', 'A', '4', '5', '6', 'B', '7', '8', '9', 'C', '*', '0', '#', 'D'];
    return (
      <>
        <rect x={0} y={0} width={w} height={h * 0.88} rx={10} fill="#1e293b" stroke="#475569" strokeWidth={2} />
        <rect x={w * 0.34} y={h * 0.88} width={w * 0.32} height={h * 0.12} fill="#334155" />
        {keys.map((k, idx) => {
          const r = Math.floor(idx / 4);
          const c = idx % 4;
          const kw = w * 0.18;
          const kh = h * 0.16;
          const kx = w * 0.1 + c * (w * 0.21);
          const ky = h * 0.09 + r * (h * 0.19);
          const isCol = c === 3;
          return (
            <g key={k}>
              <rect x={kx} y={ky} width={kw} height={kh} rx={6} fill={isCol ? '#1d4ed8' : '#334155'} stroke="#64748b" strokeWidth={1.2} />
              <text x={kx + kw / 2} y={ky + kh * 0.64} textAnchor="middle" fontSize={Math.max(12, kh * 0.45)} fontWeight={700} fill="#f8fafc">{k}</text>
            </g>
          );
        })}
      </>
    );
  }

  if (id === 'JOYSTICK') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={8} fill="#18181b" stroke="#52525b" strokeWidth={2} />
        <rect x={w * 0.25} y={h * 0.16} width={w * 0.54} height={h * 0.68} rx={6} fill="#cbd5e1" stroke="#64748b" strokeWidth={1.5} />
        <circle cx={w * 0.52} cy={h * 0.5} r={Math.min(w, h) * 0.3} fill="#27272a" stroke="#71717a" strokeWidth={2} />
        <circle cx={w * 0.52} cy={h * 0.5} r={Math.min(w, h) * 0.18} fill="#09090b" />
      </>
    );
  }

  if (id === 'PIR') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={8} fill="#15803d" stroke="#22c55e" strokeWidth={1.8} />
        <circle cx={w / 2} cy={h * 0.46} r={Math.min(w, h) * 0.38} fill="#f1f5f9" stroke="#cbd5e1" strokeWidth={2} />
        <circle cx={w / 2} cy={h * 0.46} r={Math.min(w, h) * 0.24} fill="none" stroke="#cbd5e1" strokeWidth={1.5} strokeDasharray="4 3" />
        <circle cx={w / 2} cy={h * 0.46} r={Math.min(w, h) * 0.1} fill="none" stroke="#cbd5e1" strokeWidth={1.5} />
      </>
    );
  }

  if (id === 'IR_SENSOR') {
    return (
      <>
        <rect x={0} y={0} width={w * 0.84} height={h} rx={5} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.6} />
        <rect x={w * 0.28} y={h * 0.24} width={w * 0.2} height={h * 0.52} rx={2} fill="#2563eb" stroke="#93c5fd" strokeWidth={1} />
        <rect x={w * 0.78} y={h * 0.18} width={w * 0.2} height={h * 0.24} rx={5} fill="#0f172a" />
        <rect x={w * 0.78} y={h * 0.58} width={w * 0.2} height={h * 0.24} rx={5} fill="#e2e8f0" />
      </>
    );
  }

  if (id === 'SOIL_MOISTURE') {
    return (
      <>
        <rect x={w * 0.56} y={h * 0.12} width={w * 0.44} height={h * 0.76} rx={6} fill="#991b1b" stroke="#ef4444" strokeWidth={1.6} />
        {/* Two metallic sensor prongs */}
        <path d={`M ${w * 0.58} ${h * 0.22} H ${w * 0.12} L ${w * 0.03} ${h * 0.32} L ${w * 0.12} ${h * 0.42} H ${w * 0.58} Z`} fill="#eab308" stroke="#a16207" strokeWidth={1.5} />
        <path d={`M ${w * 0.58} ${h * 0.58} H ${w * 0.12} L ${w * 0.03} ${h * 0.68} L ${w * 0.12} ${h * 0.78} H ${w * 0.58} Z`} fill="#eab308" stroke="#a16207" strokeWidth={1.5} />
      </>
    );
  }

  if (id === 'DHT11') {
    return (
      <>
        <rect x={w * 0.08} y={h * 0.08} width={w * 0.84} height={h * 0.68} rx={5} fill="#0284c7" stroke="#38bdf8" strokeWidth={1.8} />
        <rect x={w * 0.18} y={h * 0.18} width={w * 0.64} height={h * 0.46} rx={3} fill="#0369a1" />
        {[0, 1, 2, 3].map((r) =>
          [0, 1, 2, 3].map((c) => (
            <rect
              key={`${r}-${c}`}
              x={w * (0.24 + c * 0.14)}
              y={h * (0.22 + r * 0.1)}
              width={w * 0.09}
              height={h * 0.06}
              rx={1}
              fill="#0c4a6e"
            />
          )),
        )}
        <text x={w / 2} y={h * 0.71} textAnchor="middle" fontSize={10} fontWeight={700} fill="#e0f2fe">DHT11</text>
      </>
    );
  }

  if (id === 'MQ2') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={5} fill="#991b1b" stroke="#ef4444" strokeWidth={1.6} />
        <circle cx={w / 2} cy={h * 0.36} r={w * 0.38} fill="#cbd5e1" stroke="#64748b" strokeWidth={2} />
        <circle cx={w / 2} cy={h * 0.36} r={w * 0.28} fill="#475569" stroke="#94a3b8" strokeWidth={1.5} strokeDasharray="3 2" />
        <text x={w / 2} y={h * 0.72} textAnchor="middle" fontSize={11} fontWeight={700} fill="#fee2e2">MQ-2</text>
      </>
    );
  }

  if (id === 'ROBOT_ARM') {
    return (
      <>
        <rect x={w * 0.12} y={h * 0.74} width={w * 0.76} height={h * 0.22} rx={8} fill="#1e293b" stroke="#64748b" strokeWidth={2} />
        {/* Articulated arm segments */}
        <path d={`M ${w * 0.42} ${h * 0.74} L ${w * 0.28} ${h * 0.4} L ${w * 0.62} ${h * 0.22}`} fill="none" stroke="#f59e0b" strokeWidth={16} strokeLinecap="round" strokeLinejoin="round" />
        <path d={`M ${w * 0.62} ${h * 0.22} L ${w * 0.78} ${h * 0.3} M ${w * 0.62} ${h * 0.22} L ${w * 0.76} ${h * 0.14}`} fill="none" stroke="#cbd5e1" strokeWidth={6} strokeLinecap="round" />
        <circle cx={w * 0.42} cy={h * 0.74} r={14} fill="#334155" stroke="#94a3b8" strokeWidth={2} />
        <circle cx={w * 0.28} cy={h * 0.4} r={12} fill="#334155" stroke="#94a3b8" strokeWidth={2} />
        <circle cx={w * 0.62} cy={h * 0.22} r={10} fill="#334155" stroke="#94a3b8" strokeWidth={2} />
      </>
    );
  }

  if (id === 'NEOPIXEL_STRIP') {
    return (
      <>
        <rect x={0} y={h * 0.12} width={w} height={h * 0.76} rx={4} fill="#f8fafc" stroke="#94a3b8" strokeWidth={1.6} />
        {[0, 1, 2, 3, 4, 5].map((i) => {
          const lx = w * (0.14 + i * 0.14);
          return (
            <g key={i}>
              <rect x={lx} y={h * 0.22} width={w * 0.08} height={h * 0.56} rx={2} fill="#e2e8f0" stroke="#64748b" strokeWidth={1.2} />
              <circle cx={lx + w * 0.04} cy={h * 0.5} r={h * 0.16} fill={['#ef4444', '#f59e0b', '#22c55e', '#06b6d4', '#3b82f6', '#a855f7'][i]} />
            </g>
          );
        })}
      </>
    );
  }

  if (id === 'LED_MATRIX') {
    const dots = thumb ? 4 : 8;
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#991b1b" stroke="#ef4444" strokeWidth={1.8} />
        <rect x={w * 0.08} y={h * 0.06} width={w * 0.84} height={h * 0.74} rx={4} fill="#18181b" />
        {Array.from({ length: dots }).map((_, r) =>
          Array.from({ length: dots }).map((__, c) => (
            <circle
              key={`${r}-${c}`}
              cx={w * (0.15 + (c * 0.7) / Math.max(1, dots - 1))}
              cy={h * (0.13 + (r * 0.6) / Math.max(1, dots - 1))}
              r={thumb ? 8 : 6}
              fill={(r + c) % 3 === 0 ? '#ef4444' : '#3f3f46'}
            />
          )),
        )}
      </>
    );
  }

  if (id === 'STEPPER_28BYJ') {
    return (
      <>
        {/* ULN2003 driver board left */}
        <rect x={0} y={h * 0.12} width={w * 0.36} height={h * 0.76} rx={5} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.6} />
        <rect x={w * 0.14} y={h * 0.3} width={w * 0.12} height={h * 0.4} rx={2} fill="#0f172a" />
        {/* Cable */}
        <line x1={w * 0.36} y1={h * 0.5} x2={w * 0.52} y2={h * 0.5} stroke="#94a3b8" strokeWidth={4} />
        {/* Silver stepper motor right */}
        <circle cx={w * 0.74} cy={h * 0.5} r={h * 0.42} fill="#cbd5e1" stroke="#64748b" strokeWidth={2} />
        <circle cx={w * 0.74} cy={h * 0.5} r={h * 0.24} fill="#2563eb" />
        <circle cx={w * 0.74} cy={h * 0.5} r={h * 0.09} fill="#eab308" />
      </>
    );
  }

  if (id === 'TRAFFIC_LIGHT') {
    return (
      <>
        <rect x={w * 0.1} y={0} width={w * 0.8} height={h * 0.9} rx={8} fill="#18181b" stroke="#52525b" strokeWidth={2} />
        <circle cx={w / 2} cy={h * 0.2} r={w * 0.22} fill="#ef4444" stroke="#450a0a" strokeWidth={2} />
        <circle cx={w / 2} cy={h * 0.45} r={w * 0.22} fill="#eab308" stroke="#422006" strokeWidth={2} />
        <circle cx={w / 2} cy={h * 0.7} r={w * 0.22} fill="#22c55e" stroke="#052e16" strokeWidth={2} />
      </>
    );
  }

  if (id === 'RFID_RC522') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={8} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.8} />
        <rect x={w * 0.14} y={h * 0.1} width={w * 0.72} height={h * 0.46} rx={6} fill="none" stroke="#eab308" strokeWidth={2.5} />
        <rect x={w * 0.22} y={h * 0.16} width={w * 0.56} height={h * 0.34} rx={4} fill="none" stroke="#eab308" strokeWidth={1.8} />
        <rect x={w * 0.38} y={h * 0.64} width={w * 0.24} height={h * 0.16} rx={2} fill="#0f172a" />
        <text x={w / 2} y={h * 0.36} textAnchor="middle" fontSize={16} fontWeight={700} fill="#eff6ff">RC522</text>
      </>
    );
  }

  if (id === 'ROTARY_ENCODER') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#18181b" stroke="#52525b" strokeWidth={1.8} />
        <rect x={w * 0.22} y={h * 0.14} width={w * 0.56} height={h * 0.46} rx={4} fill="#94a3b8" />
        <circle cx={w / 2} cy={h * 0.37} r={w * 0.24} fill="#cbd5e1" stroke="#475569" strokeWidth={2} />
        <line x1={w / 2} y1={h * 0.37} x2={w / 2} y2={h * 0.2} stroke="#0f172a" strokeWidth={2.5} />
      </>
    );
  }

  if (id === 'FLAME_SENSOR') {
    return (
      <>
        <rect x={w * 0.14} y={0} width={w * 0.86} height={h} rx={5} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.6} />
        <rect x={0} y={h * 0.34} width={w * 0.22} height={h * 0.32} rx={6} fill="#09090b" stroke="#475569" strokeWidth={1.5} />
        <rect x={w * 0.34} y={h * 0.26} width={w * 0.22} height={h * 0.48} rx={2} fill="#2563eb" stroke="#93c5fd" strokeWidth={1} />
      </>
    );
  }

  if (id === 'RAIN_SENSOR') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={5} fill="#0f172a" stroke="#475569" strokeWidth={1.8} />
        {Array.from({ length: 8 }).map((_, i) => (
          <line
            key={i}
            x1={w * (0.1 + i * 0.1)}
            y1={h * (i % 2 === 0 ? 0.15 : 0.28)}
            x2={w * (0.1 + i * 0.1)}
            y2={h * (i % 2 === 0 ? 0.72 : 0.85)}
            stroke="#eab308"
            strokeWidth={4}
            strokeLinecap="round"
          />
        ))}
      </>
    );
  }

  if (id === 'SOUND_SENSOR') {
    return (
      <>
        <rect x={w * 0.16} y={0} width={w * 0.84} height={h} rx={5} fill="#991b1b" stroke="#ef4444" strokeWidth={1.6} />
        <circle cx={w * 0.16} cy={h * 0.5} r={h * 0.4} fill="#cbd5e1" stroke="#475569" strokeWidth={2} />
        <circle cx={w * 0.16} cy={h * 0.5} r={h * 0.24} fill="#09090b" />
        <rect x={w * 0.42} y={h * 0.25} width={w * 0.22} height={h * 0.5} rx={2} fill="#2563eb" />
      </>
    );
  }

  if (id === 'MPU6050') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={5} fill="#1d4ed8" stroke="#60a5fa" strokeWidth={1.6} />
        <rect x={w * 0.34} y={h * 0.28} width={w * 0.32} height={h * 0.26} rx={2} fill="#0f172a" stroke="#94a3b8" strokeWidth={1} />
        <path d={`M ${w * 0.2} ${h * 0.7} h ${w * 0.28} m -6 -4 l 6 4 l -6 4`} fill="none" stroke="#f8fafc" strokeWidth={1.8} />
        <path d={`M ${w * 0.2} ${h * 0.7} v -${h * 0.22} m -4 6 l 4 -6 l 4 6`} fill="none" stroke="#f8fafc" strokeWidth={1.8} />
      </>
    );
  }

  if (id === 'MULTIMETER') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={18} fill="#eab308" stroke="#ca8a04" strokeWidth={2.5} />
        <rect x={w * 0.08} y={h * 0.06} width={w * 0.84} height={h * 0.88} rx={12} fill="#1e293b" />
        {/* LCD readout */}
        <rect x={w * 0.16} y={h * 0.12} width={w * 0.68} height={h * 0.22} rx={6} fill="#94a3b8" stroke="#475569" strokeWidth={1.5} />
        <text x={w * 0.78} y={h * 0.27} textAnchor="end" fontSize={Math.max(14, h * 0.09)} fontWeight={700} fontFamily="JetBrains Mono, monospace" fill="#0f172a">
          0.00 V
        </text>
        {/* Rotary dial */}
        <circle cx={w * 0.5} cy={h * 0.58} r={w * 0.24} fill="#334155" stroke="#94a3b8" strokeWidth={2} />
        <rect x={w * 0.46} y={h * 0.36} width={w * 0.08} height={h * 0.3} rx={3} fill="#f8fafc" transform={`rotate(-25 ${w * 0.5} ${h * 0.58})`} />
        {/* Probe sockets */}
        <circle cx={w * 0.33} cy={h * 0.86} r={10} fill="#ef4444" stroke="#09090b" strokeWidth={2} />
        <circle cx={w * 0.67} cy={h * 0.86} r={10} fill="#09090b" stroke="#64748b" strokeWidth={2} />
      </>
    );
  }

  if (id === 'DIP_SWITCH') {
    return (
      <>
        <rect x={0} y={h * 0.12} width={w} height={h * 0.76} rx={4} fill="#dc2626" stroke="#f87171" strokeWidth={1.5} />
        {[0, 1, 2, 3].map((i) => (
          <g key={i}>
            <rect x={w * (0.12 + i * 0.21)} y={h * 0.28} width={w * 0.13} height={h * 0.44} rx={1.5} fill="#7f1d1d" />
            <rect x={w * (0.12 + i * 0.21)} y={h * (i % 2 === 0 ? 0.3 : 0.5)} width={w * 0.13} height={h * 0.2} rx={1} fill="#f8fafc" />
          </g>
        ))}
      </>
    );
  }

  if (id === 'TRANSISTOR_NPN') {
    return (
      <>
        {[0.24, 0.5, 0.76].map((rx, i) => (
          <line key={i} x1={w * rx} y1={h * 0.5} x2={w * rx} y2={h} stroke="#94a3b8" strokeWidth={2.8} />
        ))}
        <path d={`M ${w * 0.16} ${h * 0.52} V ${h * 0.25} A ${w * 0.34} ${h * 0.24} 0 0 1 ${w * 0.84} ${h * 0.25} V ${h * 0.52} Z`} fill="#18181b" stroke="#52525b" strokeWidth={1.8} />
        <text x={w / 2} y={h * 0.42} textAnchor="middle" fontSize={10} fontWeight={600} fill="#cbd5e1">2N22</text>
      </>
    );
  }

  if (id === 'BARRIER_GATE') {
    return (
      <>
        <rect x={w * 0.08} y={h * 0.36} width={w * 0.22} height={h * 0.56} rx={6} fill="#eab308" stroke="#ca8a04" strokeWidth={2} />
        {!hideDynamicArm && (
          <>
            <circle cx={w * 0.19} cy={h * 0.44} r={7} fill="#ef4444" />
            {/* Red-white barrier arm */}
            <rect x={w * 0.18} y={h * 0.48} width={w * 0.76} height={14} rx={4} fill="#f8fafc" stroke="#94a3b8" strokeWidth={1.5} />
            {[0.28, 0.44, 0.6, 0.76].map((rx, i) => (
              <rect key={i} x={w * rx} y={h * 0.48} width={w * 0.08} height={14} fill="#ef4444" />
            ))}
          </>
        )}
      </>
    );
  }

  if (id === 'CONVEYOR') {
    return (
      <>
        <rect x={w * 0.06} y={h * 0.36} width={w * 0.88} height={h * 0.36} rx={16} fill="#334155" stroke="#94a3b8" strokeWidth={2} />
        <circle cx={w * 0.14} cy={h * 0.54} r={h * 0.14} fill="#64748b" />
        <circle cx={w * 0.86} cy={h * 0.54} r={h * 0.14} fill="#64748b" />
        {/* Package box + IR gate */}
        <rect x={w * 0.36} y={h * 0.16} width={w * 0.14} height={h * 0.2} rx={3} fill="#d97706" stroke="#fde68a" strokeWidth={1.2} />
        <rect x={w * 0.64} y={h * 0.18} width={10} height={h * 0.2} rx={2} fill="#ef4444" />
      </>
    );
  }

  if (id === 'WATER_TANK') {
    return (
      <>
        <rect x={w * 0.14} y={h * 0.1} width={w * 0.72} height={h * 0.8} rx={8} fill="#0f172a" stroke="#64748b" strokeWidth={2} />
        <rect x={w * 0.17} y={h * 0.44} width={w * 0.66} height={h * 0.43} rx={5} fill="#0284c7" fillOpacity={0.65} />
        <rect x={w * 0.22} y={h * 0.64} width={w * 0.2} height={h * 0.18} rx={3} fill="#334155" stroke="#94a3b8" strokeWidth={1.2} />
        <path d={`M ${w * 0.32} ${h * 0.64} V ${h * 0.18} H ${w * 0.65}`} fill="none" stroke="#38bdf8" strokeWidth={5} strokeLinecap="round" />
      </>
    );
  }

  if (id === 'TEXT_NOTE') {
    return (
      <>
        <rect x={0} y={0} width={w} height={h} rx={6} fill="#fef3c7" stroke="#f59e0b" strokeWidth={1.8} />
        <line x1={12} y1={h * 0.36} x2={w - 12} y2={h * 0.36} stroke="#d97706" strokeWidth={2} strokeOpacity={0.5} />
        <line x1={12} y1={h * 0.64} x2={w * 0.72} y2={h * 0.64} stroke="#d97706" strokeWidth={2} strokeOpacity={0.4} />
      </>
    );
  }

  if (id === 'GND') {
    return (
      <>
        <line x1={w * 0.5} y1={0} x2={w * 0.5} y2={h * 0.44} stroke="#94a3b8" strokeWidth={3} strokeLinecap="round" />
        <line x1={w * 0.15} y1={h * 0.44} x2={w * 0.85} y2={h * 0.44} stroke="#94a3b8" strokeWidth={3.2} strokeLinecap="round" />
        <line x1={w * 0.28} y1={h * 0.64} x2={w * 0.72} y2={h * 0.64} stroke="#94a3b8" strokeWidth={2.8} strokeLinecap="round" />
        <line x1={w * 0.4} y1={h * 0.84} x2={w * 0.6} y2={h * 0.84} stroke="#94a3b8" strokeWidth={2.4} strokeLinecap="round" />
      </>
    );
  }

  // Fallback safety net (never reached for the 52 catalog IDs)
  return (
    <>
      <rect x={0} y={0} width={w} height={h} rx={6} fill="#1e293b" stroke="#64748b" strokeWidth={1.5} />
      <text x={w / 2} y={h / 2 + 4} textAnchor="middle" fontSize={12} fontWeight={500} fill="#f8fafc">
        {spec.name.id}
      </text>
    </>
  );
}
