import type { ReactNode } from "react";

/** One labelled row of the settings panel. */
export function Row({ label, hint, children, htmlFor }: { label: string; hint?: string; children: ReactNode; htmlFor?: string }) {
  return (
    <div className="flex items-center justify-between gap-6 border-b border-white/[.06] px-5 py-4 last:border-b-0">
      <label htmlFor={htmlFor} className="flex min-w-0 flex-col gap-0.5">
        <span className="text-[14px] font-semibold">{label}</span>
        {hint && <span className="text-[12px] text-muted">{hint}</span>}
      </label>
      <div className="flex shrink-0 items-center gap-3">{children}</div>
    </div>
  );
}

export function Card({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      {title && <h2 className="m-0 px-1 text-[13px] font-semibold text-muted">{title}</h2>}
      <div className="settings-card">{children}</div>
    </section>
  );
}

export function Toggle({ checked, onChange, label }: { checked: boolean; onChange: (value: boolean) => void; label: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className="relative h-6 w-11 rounded-full transition-colors"
      style={{ background: checked ? "var(--color-accent)" : "rgba(255,255,255,.18)" }}
    >
      <span
        className="settings-thumb absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all"
        style={{ insetInlineStart: checked ? "calc(100% - 22px)" : "2px" }}
      />
    </button>
  );
}

export function Slider({
  id,
  value,
  min,
  max,
  step = 1,
  unit = "",
  format,
  onChange,
}: {
  id: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  format?: (value: number) => string;
  onChange: (value: number) => void;
}) {
  return (
    <>
      <input
        id={id}
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="w-56"
        style={{ accentColor: "var(--color-accent)" }}
      />
      <span className="w-14 font-mono text-[12px] text-muted">{format ? format(value) : `${Math.round(value)}${unit}`}</span>
    </>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  label: string;
}) {
  return (
    <div role="radiogroup" aria-label={label} className="settings-segmented flex rounded-[10px] bg-white/[.06] p-[3px]">
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(option.value)}
            className="h-8 rounded-lg px-3.5 text-[13px] transition-colors"
            style={active ? { background: "var(--color-accent)", color: "var(--on-accent)", fontWeight: 600 } : { color: "var(--color-muted)" }}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}
