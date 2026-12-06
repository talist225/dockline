import { useEffect, useState, type MouseEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import { Menu } from "@tauri-apps/api/menu";
import AppIcon from "../widgets/AppIcon";
import { useAppMeta, useSnapshot } from "../lib/hooks";
import { native } from "../lib/native";
import { normalize, removeFromFolder, type PinnedFolder } from "../dock/pinned";
import ControlCenter from "./ControlCenter";
import TrayOverflow from "./TrayOverflow";
import TopPanel from "./TopPanel";

type PreviewItem = { hwnd: number; title: string; exe: string; minimized: boolean; active: boolean };
type Payload =
  | { kind: "previews"; windows: PreviewItem[]; edge: "top" | "bottom" }
  | { kind: "folder"; folder: PinnedFolder; edge: "top" | "bottom" }
  | { kind: "controlCenter"; edge: "top" | "bottom" }
  | { kind: "tray"; edge: "top" | "bottom"; pinned: string[] }
  | { kind: "panel"; edge: "top" | "bottom" }
  | { kind: "label"; edge: "top" | "bottom"; text: string }
  | { kind: "none" };

// Must match the layout in src-tauri/src/win/popup.rs: Windows draws the
// live images exactly into these slots.
const PAD = 10;
const CARD_PAD = 10;
const TITLE = 26;
const TITLE_GAP = 6;
const THUMB_W = 212;
const THUMB_H = 132;
const CARD_GAP = 8;

function PreviewCard({ item }: { item: PreviewItem }) {
  const meta = useAppMeta(item.exe);
  const focus = () => {
    void native.focusWindow(item.hwnd);
    void native.popupHide();
  };
  const close = (event: MouseEvent) => {
    event.stopPropagation();
    void native.closeWindow(item.hwnd);
    void native.popupHide();
  };
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={focus}
      onKeyDown={(e) => e.key === "Enter" && focus()}
      className="preview-card shrink-0 cursor-default rounded-xl border transition-colors"
      style={{
        width: CARD_PAD * 2 + THUMB_W,
        padding: CARD_PAD,
        borderColor: item.active ? "color-mix(in srgb, var(--color-accent) 70%, transparent)" : "rgba(255,255,255,.08)",
        background: "rgba(255,255,255,.04)",
      }}
    >
      <div className="flex items-center gap-2" style={{ height: TITLE, marginBottom: TITLE_GAP }}>
        <AppIcon meta={meta} size={16} />
        <span className="min-w-0 flex-1 truncate text-[12px]">{item.title}</span>
        <button
          type="button"
          aria-label="סגירת החלון"
          onClick={close}
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-[13px] text-muted hover:bg-[#f2555a] hover:text-white"
        >
          ×
        </button>
      </div>
      {/* Windows composes the live window image on top of this slot. */}
      <div className="flex items-center justify-center rounded-md bg-black/20" style={{ width: THUMB_W, height: THUMB_H }}>
        {item.minimized && (
          <div className="flex flex-col items-center gap-2 text-[11px] text-muted">
            <AppIcon meta={meta} size={40} />
            ממוזער
          </div>
        )}
      </div>
    </div>
  );
}

function FolderApp({ exe, folderId }: { exe: string; folderId: string }) {
  const meta = useAppMeta(exe);
  const { windows, active } = useSnapshot();
  const own = windows.filter((w) => w.exe === exe);

  const open = () => {
    if (own.length === 0) void native.launch(exe);
    else if (own.length === 1) void native.toggleWindow(own[0].hwnd);
    else void native.focusWindow((own.find((w) => w.hwnd !== active) ?? own[0]).hwnd);
    void native.popupHide();
  };

  const onContextMenu = async (event: MouseEvent) => {
    event.preventDefault();
    const menu = await Menu.new({
      items: [
        { id: "name", text: meta?.name ?? "", enabled: false },
        { item: "Separator" },
        { id: "new", text: "חלון חדש", action: () => void native.launch(exe) },
        {
          id: "out",
          text: "הוצאה מהתיקייה",
          action: async () => {
            const current = normalize(await native.getPinned());
            await native.setPinned(removeFromFolder(current, folderId, exe));
            void native.popupHide();
          },
        },
      ],
    });
    await menu.popup();
  };

  return (
    <button
      type="button"
      onClick={open}
      onContextMenu={onContextMenu}
      title={meta?.name}
      className="flex flex-col items-center gap-1 rounded-xl pt-2 hover:bg-white/[.08]"
      style={{ width: 76, height: 84 }}
    >
      <AppIcon meta={meta} size={40} />
      <span className="w-full truncate px-1 text-center text-[11px]">{meta?.name}</span>
      <span className="h-1 w-1 rounded-full" style={{ background: own.length > 0 ? "rgba(241,239,250,.6)" : "transparent" }} />
    </button>
  );
}

export default function Popup() {
  const [payload, setPayload] = useState<Payload>({ kind: "none" });
  const [version, setVersion] = useState(0);

  useEffect(() => {
    const unlisten = listen<Payload>("popup", (event) => {
      setPayload(event.payload);
      setVersion((v) => v + 1);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  if (payload.kind === "none") return null;
  const from = payload.edge === "top" ? "popup-from-top" : "popup-from-bottom";

  return (
    <div
      key={version}
      onMouseEnter={() => void native.popupKeep()}
      onMouseLeave={() => void native.popupHideSoon()}
      className={`popup-in ${from} glass h-full w-full overflow-hidden`}
      style={{
        ["--glass-fill" as string]: "var(--popup-fill)",
        // Windows rounds the window itself (8px); the border follows it.
        borderRadius: 8,
      }}
    >
      {payload.kind === "previews" && (
        <div className="flex" style={{ padding: PAD, gap: CARD_GAP }}>
          {payload.windows.map((item) => (
            <PreviewCard key={item.hwnd} item={item} />
          ))}
        </div>
      )}
      {payload.kind === "controlCenter" && <ControlCenter />}
      {payload.kind === "tray" && <TrayOverflow pinned={payload.pinned} />}
      {payload.kind === "panel" && <TopPanel />}
      {payload.kind === "label" && (
        <div className="flex h-full items-center justify-center truncate px-3 text-[12px] font-semibold">{payload.text}</div>
      )}
      {payload.kind === "folder" && (
        <div style={{ padding: 14 }}>
          <div className="px-1 text-[13px] font-semibold" style={{ height: 30 }}>
            {payload.folder.name}
          </div>
          <div className="grid gap-1.5" style={{ gridTemplateColumns: `repeat(${Math.min(4, payload.folder.apps.length)}, 76px)` }}>
            {payload.folder.apps.map((exe) => (
              <FolderApp key={exe} exe={exe} folderId={payload.folder.id} />
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
