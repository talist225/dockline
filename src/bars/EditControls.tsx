import { openSettings } from "../lib/bar";

/** Shown at the end of the top bar while editing. */
export default function EditControls({ onFinish, onCancel }: { onFinish: () => void; onCancel: () => void }) {
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <button
        type="button"
        onClick={() => void openSettings()}
        className="h-7 rounded-full px-3 text-[12px] text-muted hover:bg-white/10"
      >
        הגדרות
      </button>
      <button
        type="button"
        onClick={onCancel}
        className="h-7 rounded-full border border-white/15 px-3 text-[12px] hover:bg-white/10"
      >
        ביטול
      </button>
      <button
        type="button"
        onClick={onFinish}
        className="h-7 rounded-full px-3.5 text-[12px] font-semibold"
        style={{ background: "var(--color-accent)", color: "var(--on-accent)" }}
      >
        סיום
      </button>
    </div>
  );
}
