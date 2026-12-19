import { useEffect, useRef, useState } from 'react'
import { bytes } from '../format'

export type Bar = { label: string; files: number; bytes: number }

/** Single-series column chart (one hue, rounded data ends, hover tooltip). */
export function BarChart({ data, height = 180, metric }: { data: Bar[]; height?: number; metric: 'files' | 'bytes' }) {
  const [hover, setHover] = useState<number | null>(null)
  const max = Math.max(1, ...data.map((d) => d[metric]))
  const box = useRef<HTMLDivElement>(null)
  const [w, setW] = useState(320)
  useEffect(() => {
    const o = new ResizeObserver((e) => setW(Math.max(200, e[0].contentRect.width)))
    o.observe(box.current!)
    return () => o.disconnect()
  }, [])
  const pad = { l: 0, r: 0, t: 22, b: 26 }
  const ih = height - pad.t - pad.b
  const slot = (w - pad.l - pad.r) / Math.max(1, data.length)
  const bw = Math.max(2, Math.min(28, slot - 2))
  const step = Math.ceil(data.length / Math.max(2, Math.floor(w / 52)))
  return (
    <div className="chart" ref={box}>
      <svg width={w} height={height} role="img" aria-label={data.map((d) => `${d.label}: ${metric === 'files' ? d.files : bytes(d.bytes)}`).join(', ')}>
        {[0.25, 0.5, 0.75, 1].map((g) => (
          <line key={g} x1={pad.l} x2={w - pad.r} y1={pad.t + ih * (1 - g)} y2={pad.t + ih * (1 - g)} className="grid" />
        ))}
        <text x={0} y={13} className="tick">
          {metric === 'files' ? max : bytes(max)}
        </text>
        <line x1={pad.l} x2={w - pad.r} y1={pad.t + ih} y2={pad.t + ih} className="axis" />
        {data.map((d, i) => {
          const h = Math.max(d[metric] > 0 ? 2 : 0, (d[metric] / max) * ih)
          const x = pad.l + i * slot + (slot - bw) / 2
          const y = pad.t + ih - h
          const r = Math.min(4, bw / 2, h)
          return (
            <g key={d.label} onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)} onClick={() => setHover(i)}>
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
        <div className="chart-tip" style={{ left: Math.min(w - 70, Math.max(70, pad.l + hover * slot + slot / 2)) }}>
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
