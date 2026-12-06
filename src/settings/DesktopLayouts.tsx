import { useCallback, useEffect, useState } from "react";
import { native, type SavedLayout } from "../lib/native";
import { Card } from "./controls";

const when = new Intl.DateTimeFormat("he-IL", { weekday: "short", day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" });

/**
 * Backups of where the desktop icons sit. Saved automatically every half
 * hour (when something changed), restored automatically when the screen
 * size comes back after a game, and restorable here by hand.
 */
export default function DesktopLayouts() {
  const [list, setList] = useState<SavedLayout[]>([]);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ text: string; error?: boolean } | null>(null);

  const refresh = useCallback(() => {
    native.desktopLayouts().then(setList).catch(() => {});
  }, []);
  useEffect(refresh, [refresh]);

  const run = async (work: () => Promise<string>) => {
    setBusy(true);
    setNote(null);
    try {
      setNote({ text: await work() });
    } catch (error) {
      setNote({ text: String(error), error: true });
    } finally {
      setBusy(false);
      refresh();
    }
  };

  return (
    <Card title="סידור הסמלים בשולחן העבודה">
      <div className="flex flex-col gap-1 px-5 pt-4 text-[13px] text-muted">
        <p className="m-0">
          הסידור נשמר אוטומטית כל חצי שעה, אם השתנה. כשמשחק משנה את רזולוציית המסך ו-Windows מפזר את הסמלים, הסידור האחרון חוזר לבד.
        </p>
      </div>
      <div className="flex flex-wrap items-center gap-3 px-5 py-3">
        <button
          type="button"
          disabled={busy}
          onClick={() => void run(async () => `נשמר: ${await native.saveDesktopLayout()} סמלים`)}
          className="h-9 rounded-lg px-4 text-[13px] font-semibold disabled:opacity-50"
          style={{ background: "var(--color-accent)", color: "var(--on-accent)" }}
        >
          שמירת הסידור הנוכחי
        </button>
        {note && (
          <span role="status" className="text-[12px]" style={{ color: note.error ? "#ff9a9e" : "var(--color-muted)" }}>
            {note.text}
          </span>
        )}
      </div>
      {list.length === 0 ? (
        <div className="border-t border-white/[.06] px-5 py-4 text-[13px] text-muted">עוד אין גיבויים. סדרו את הסמלים איך שנוח ולחצו "שמירה".</div>
      ) : (
        list.map((layout) => (
          <div key={layout.index} className="flex items-center gap-3 border-t border-white/[.06] px-5 py-3">
            <div className="flex min-w-0 flex-1 flex-col">
              <span className="text-[14px]">{when.format(new Date(layout.savedAt * 1000))}</span>
              <span className="text-[12px] text-muted">
                {layout.icons} סמלים · <span dir="ltr">{layout.width}×{layout.height}</span>
                {!layout.fitsScreen && " · גודל מסך אחר"}
              </span>
            </div>
            <button
              type="button"
              disabled={busy || !layout.fitsScreen}
              title={layout.fitsScreen ? undefined : "נשמר בגודל מסך אחר"}
              onClick={() => void run(async () => {
                const moved = await native.restoreDesktopLayout(layout.index);
                return moved === 0 ? "הסמלים כבר במקום" : `הוחזרו ${moved} סמלים`;
              })}
              className="h-8 rounded-lg border border-white/15 px-3 text-[13px] hover:bg-white/10 disabled:opacity-40"
            >
              שחזור
            </button>
          </div>
        ))
      )}
    </Card>
  );
}
