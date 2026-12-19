// The LocalSendNAS mark, used as the state of the NAS: full ring when ready,
// segments lighting up one after the other while files arrive.
const arc = (k: number) => {
  const p = (deg: number) => {
    const a = (deg * Math.PI) / 180
    return `${(128 + 96 * Math.cos(a)).toFixed(1)} ${(128 + 96 * Math.sin(a)).toFixed(1)}`
  }
  const start = k * 45 - 90 - 11
  return `M${p(start)} A96 96 0 0 1 ${p(start + 22)}`
}

export function Ring({ progress, off, size = 132 }: { progress: number | null; off?: boolean; size?: number }) {
  const lit = progress === null ? 8 : Math.floor(progress * 8)
  return (
    <svg className={`ring ${off ? 'off' : ''}`} viewBox="16 16 224 224" width={size} height={size} aria-hidden="true">
      <g fill="none" strokeWidth="18" strokeLinecap="round">
        {Array.from({ length: 8 }, (_, k) => (
          <path key={k} d={arc(k)} className={k < lit ? 'on' : k === lit ? 'next' : 'wait'} />
        ))}
      </g>
      <circle cx="128" cy="128" r="68" />
      <g fill="none" stroke="#fff" strokeWidth="10" strokeLinecap="round" strokeLinejoin="round">
        <path d="M78 147 V109 L103 147 V109" />
        <path d="M114 147 L128 109 L142 147 M119 135 H137" />
        <path d="M177 115 C174 111 170 109 165 109 C158 109 153 113 153 118.5 C153 131 178 124.5 178 137 C178 143 172.5 147 165 147 C159 147 154.5 145 152 141" />
      </g>
    </svg>
  )
}
