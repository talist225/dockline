import { openSettings } from "../lib/bar";
import { native, type TrayIcon } from "../lib/native";
import { useTray } from "../lib/system";
import { TrayIconButton } from "../widgets/tray";

// Must match the tray constants in src-tauri/src/win/popup.rs.
const PAD = 10;
const CELL_W = 64;
const CELL_H = 58;
const GAP = 4;
const COLUMNS = 5;
const FOOTER = 34;

/** A short name for an icon: its app's file name, else its tooltip. */
function shortName(icon: TrayIcon): string {
  const file = (icon.exe.split(/[\\/]/).pop() ?? "").replace(/\.exe$/i, "");
  return file || icon.tip.split("\n")[0] || "";
}

/** Tray icons that aren't on the bar, each with its name. */
export default function TrayOverflow({ pinned }: { pinned: string[] }) {
  const icons = useTray().filter((icon) => !pinned.includes(icon.key));
  return (
    <div className="flex h-full flex-col" style={{ padding: PAD, paddingBottom: 0 }}>
      <div
        className="grid justify-center"
        style={{ gridTemplateColumns: `repeat(${Math.max(1, Math.min(COLUMNS, icons.length))}, ${CELL_W}px)`, gap: GAP, gridAutoRows: CELL_H }}
      >
        {icons.map((icon) => (
          <div key={icon.id} className="card flex flex-col items-center justify-center gap-0.5" style={{ borderRadius: 10 }}>
            <TrayIconButton icon={icon} size={20} />
            <span className="w-full truncate px-1 text-center text-[11px] leading-tight text-muted">{shortName(icon)}</span>
          </div>
        ))}
      </div>
      <div className="mt-auto flex items-center justify-center border-t" style={{ height: FOOTER - 6, marginTop: PAD, borderColor: "var(--card-stroke)" }}>
        <button
          type="button"
          onClick={() => {
            void openSettings("tray");
            void native.popupHide();
          }}
          className="rounded-md px-2 py-1 text-[11px] text-muted hover:bg-white/[.08] hover:text-white"
        >
          בחירת סמלים שיופיעו בשורה…
        </button>
      </div>
    </div>
  );
}
