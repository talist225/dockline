import { addWidget, findWidget, pinnedTrayKeys, updateWidgetOptions, type Config } from "../lib/config";
import { useTray } from "../lib/system";
import { Card, Row, Toggle } from "./controls";

function appName(exe: string) {
  return (exe.split(/[\\/]/).pop() ?? exe).replace(/\.exe$/i, "");
}

/** Which tray icons always show on the bar; the rest go behind "…". */
export default function TraySettings({ config, update }: { config: Config; update: (next: Config) => void }) {
  const icons = useTray();
  const found = findWidget(config, "tray");

  if (!found) {
    return (
      <Card>
        <Row label="אין ווידג'ט מגש" hint="הוספה לצד השמאלי של השורה העליונה">
          <button
            type="button"
            onClick={() => update(addWidget(config, "topBar.end", "tray"))}
            className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10"
          >
            הוספה
          </button>
        </Row>
      </Card>
    );
  }

  const pinned = pinnedTrayKeys(found.ref);
  const setPinned = (key: string, on: boolean) => {
    const next = on ? [...pinned.filter((k) => k !== key), key] : pinned.filter((k) => k !== key);
    update(updateWidgetOptions(config, found.zone, found.ref.id, { pinned: next }));
  };

  return (
    <Card title="סמלים שמופיעים תמיד בשורה. כל השאר מאחורי הכפתור …">
      {icons.length === 0 && <div className="px-5 py-4 text-[13px] text-muted">אין כרגע סמלים במגש</div>}
      {icons.map((icon) => (
        <div key={icon.id} className="flex items-center gap-3 border-b border-white/[.06] px-5 py-3 last:border-b-0">
          {icon.icon ? (
            <img src={icon.icon} alt="" className="h-5 w-5 shrink-0" />
          ) : (
            <span className="h-5 w-5 shrink-0 rounded bg-white/15" />
          )}
          <div className="flex min-w-0 flex-1 flex-col">
            <span className="truncate text-[14px] font-semibold">{appName(icon.exe) || "אפליקציה"}</span>
            {icon.tip && <span className="truncate text-[12px] text-muted">{icon.tip}</span>}
          </div>
          <Toggle checked={pinned.includes(icon.key)} onChange={(on) => setPinned(icon.key, on)} label={`${appName(icon.exe)} בשורה`} />
        </div>
      ))}
    </Card>
  );
}
