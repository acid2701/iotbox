import React from 'react';
import { FeedThumbData } from '../types';

interface SchematicThumbProps {
  thumb: FeedThumbData;
  title: string;
  className?: string;
}

function isBoardType(t: string): boolean {
  return (
    t === 'UNO' ||
    t === 'NANO' ||
    t === 'MEGA' ||
    t === 'NODEMCU' ||
    t === 'ESP32_DEVKIT' ||
    t === 'ESP32_CAM' ||
    t === 'WEMOS_D1_MINI' ||
    t === 'RPI_PICO' ||
    t === 'RPI_4' ||
    t === 'STM32_BLUEPILL'
  );
}

export const SchematicThumb: React.FC<SchematicThumbProps> = ({ thumb, title, className }) => {
  const vb = thumb.vb && thumb.vb.length === 4 ? thumb.vb : [0, 0, 400, 250];
  const comps = Array.isArray(thumb.comps) ? thumb.comps : [];
  const wires = Array.isArray(thumb.wires) ? thumb.wires : [];

  return (
    <div className={`schematic-thumb ${className ?? ''}`}>
      <svg
        viewBox={`${vb[0]} ${vb[1]} ${vb[2]} ${vb[3]}`}
        width="400"
        height="250"
        role="img"
        aria-label={`Skema rangkaian ${title}`}
        preserveAspectRatio="xMidYMid meet"
      >
        {wires.map((w, i) => (
          <line
            key={i}
            x1={w.x1}
            y1={w.y1}
            x2={w.x2}
            y2={w.y2}
            stroke={w.c || '#5e6ad2'}
            strokeWidth={Math.max(3, Math.min(8, vb[2] / 90))}
            strokeLinecap="round"
            opacity={0.9}
          />
        ))}
        {comps.map((c, i) => {
          const isBoard = isBoardType(c.t);
          return (
            <g key={i}>
              <rect
                x={c.x}
                y={c.y}
                width={c.w}
                height={c.h}
                rx={isBoard ? 10 : 6}
                className={isBoard ? 'thumb-part-board' : 'thumb-part-node'}
                strokeWidth={Math.max(1.5, Math.min(3, vb[2] / 220))}
              />
              {isBoard && (
                <text
                  x={c.x + c.w / 2}
                  y={c.y + c.h / 2 + 5}
                  textAnchor="middle"
                  className="thumb-part-label"
                  fontSize={Math.max(14, Math.min(24, c.w / 7))}
                >
                  {c.t}
                </text>
              )}
            </g>
          );
        })}
        {comps.length === 0 && (
          <text x={vb[0] + vb[2] / 2} y={vb[1] + vb[3] / 2} textAnchor="middle" className="thumb-empty-label" fontSize={16}>
            Rangkaian kosong
          </text>
        )}
      </svg>
    </div>
  );
};
