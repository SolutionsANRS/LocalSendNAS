/** 6-digit access code: numeric keypad on phones, anything but digits ignored. */
export const isCode = (s: string) => /^\d{6}$/.test(s)

export function CodeInput({ label, value, onChange, autoFocus, isNew, disabled, error }: {
  label: string
  value: string
  onChange: (v: string) => void
  autoFocus?: boolean
  isNew?: boolean
  disabled?: boolean
  error?: string | null
}) {
  return (
    <label className="field code-field">
      <span>{label}</span>
      <div className="code-cells">
        <input
          className="code-input"
          type="password"
          inputMode="numeric"
          pattern="[0-9]*"
          value={value}
          onChange={(e) => onChange(e.target.value.replace(/\D/g, '').slice(0, 6))}
          autoComplete={isNew ? 'new-password' : 'current-password'}
          autoFocus={autoFocus}
          disabled={disabled}
        />
        {Array.from({ length: 6 }, (_, i) => (
          <i key={i} aria-hidden="true" className={i < value.length ? 'full' : i === value.length ? 'next' : ''} />
        ))}
      </div>
      {error && <small className="err-text" role="alert">{error}</small>}
    </label>
  )
}
