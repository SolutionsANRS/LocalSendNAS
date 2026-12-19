import { useState } from 'react'
import { bytes } from '../format'

export type Bar = { label: string; files: number; bytes: number }

/** Single-series column chart (one hue, rounded data ends, hover tooltip). */
export function BarChart({ data, height = 180, metric }: { data: Bar[]; height?: number; metric: 'files' | 'bytes' }) {
  const [hover, setHover] = useState<number | null>(null)
  const max = Math.max(1, ...data.map((d) => d[metric]))
  const w = 600
  const pad = { l: 8, r: 8, t: 12, b: 26 }
  const ih = height - pad.t - pad.b
  const slot = (w - pad.l - pad.r) / Math.max(1, data.length)
  const bw = Math.max(2, Math.min(28, slot - 2))
  const step = Math.ceil(data.length / 8)
  return (
    <div className="chart">
      <svg viewBox={`0 0 ${w} ${height}`} role="img" aria-label="chart" preserveAspectRatio="none">
        {[0.25, 0.5, 0.75, 1].map((g) => (
          <line key={g} x1={pad.l} x2={w - pad.r} y1={pad.t + ih * (1 - g)} y2={pad.t + ih * (1 - g)} className="grid" />
        ))}
        <line x1={pad.l} x2={w - pad.r} y1={pad.t + ih} y2={pad.t + ih} className="axis" />
        {data.map((d, i) => {
          const h = Math.max(d[metric] > 0 ? 2 : 0, (d[metric] / max) * ih)
          const x = pad.l + i * slot + (slot - bw) / 2
          const y = pad.t + ih - h
          const r = Math.min(4, bw / 2, h)
          return (
            <g key={d.label} onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)}>
              <rect x={pad.l + i * slot} y={pad.t} width={slot} height={ih} fill="transparent" />
              {h > 0 && (
                <path
                  className={`bar ${hover === i ? 'hover' : ''}`}
                  d={`M${x},${y + h} V${y + r} Q${x},${y} ${x + r},${y} H${x + bw - r} Q${x + bw},${y} ${x + bw},${y + r} V${y + h} Z`}
                />
              )}
              {i % step === 0 && (
                <text x={pad.l + i * slot + slot / 2} y={height - 8} className="tick" textAnchor="middle">
                  {d.label}
                </text>
              )}
            </g>
          )
        })}
      </svg>
      {hover !== null && data[hover] && (
        <div className="chart-tip" style={{ left: `${((pad.l + hover * slot + slot / 2) / w) * 100}%` }}>
          <strong>{data[hover].label}</strong>
          <span>
            {data[hover].files} · {bytes(data[hover].bytes)}
          </span>
        </div>
      )}
    </div>
  )
}

/** Horizontal proportion bars (a ranked list, single hue). */
export function BarList({ items }: { items: { label: string; value: number; sub: string }[] }) {
  const max = Math.max(1, ...items.map((i) => i.value))
  return (
    <ul className="barlist">
      {items.map((i) => (
        <li key={i.label} title={`${i.label} — ${i.sub}`}>
          <div className="barlist-row">
            <span>{i.label}</span>
            <span className="muted">{i.sub}</span>
          </div>
          <div className="barlist-track">
            <div className="barlist-fill" style={{ width: `${(i.value / max) * 100}%` }} />
          </div>
        </li>
      ))}
    </ul>
  )
}
