import { useRef, useState, type DragEvent } from "react";
import { Menu } from "@tauri-apps/api/menu";
import {
  addWidget,
  getZone,
  moveWidget,
  removeWidget,
  saveConfig,
  type Config,
  type ZoneKey,
} from "../lib/config";
import { renderWidget, widgetLabel, WIDGET_TYPES } from "../widgets/widgets";

const DRAG_TYPE = "application/x-taskbar-widget";

type Props = {
  zone: ZoneKey;
  config: Config;
  editing: boolean;
  label: string;
  align: "start" | "center" | "end";
  className?: string;
};

/** One zone of a bar. In edit mode its widgets can be dragged, added and removed. */
export default function Zone({ zone, config, editing, label, align, className = "" }: Props) {
  const items = getZone(config, zone);
  const listRef = useRef<HTMLDivElement>(null);
  const [dropIndex, setDropIndex] = useState<number | null>(null);
  const justify = { start: "justify-start", center: "justify-center", end: "justify-end" }[align];

  if (!editing) {
    return (
      <div className={`flex min-w-0 items-center gap-1.5 ${justify} ${className}`}>
        {items.map((item) => (
          <div key={item.id} className="flex min-w-0 items-center">
            {renderWidget(item)}
          </div>
        ))}
      </div>
    );
  }

  // Where would a drop at clientX land? Works for RTL and LTR.
  const indexAt = (clientX: number): number => {
    const chips = listRef.current ? Array.from(listRef.current.querySelectorAll<HTMLElement>("[data-chip]")) : [];
    const rtl = getComputedStyle(listRef.current ?? document.body).direction === "rtl";
    return chips.filter((chip) => {
      const box = chip.getBoundingClientRect();
      const middle = box.left + box.width / 2;
      return rtl ? clientX < middle : clientX > middle;
    }).length;
  };

  const onDragOver = (event: DragEvent) => {
    if (!event.dataTransfer.types.includes(DRAG_TYPE)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    setDropIndex(indexAt(event.clientX));
  };

  const onDrop = (event: DragEvent) => {
    event.preventDefault();
    const raw = event.dataTransfer.getData(DRAG_TYPE);
    setDropIndex(null);
    if (!raw) return;
    const { from, id } = JSON.parse(raw) as { from: ZoneKey; id: string };
    void saveConfig(moveWidget(config, from, id, zone, indexAt(event.clientX)));
  };

  const openAddMenu = async () => {
    const menu = await Menu.new({
      items: WIDGET_TYPES.map((w) => ({
        id: w.type,
        text: w.label,
        action: () => void saveConfig(addWidget(config, zone, w.type)),
      })),
    });
    await menu.popup();
  };

  const marker = <div className="h-6 w-0.5 shrink-0 rounded-full" style={{ background: "var(--color-accent)" }} />;

  return (
    <div
      ref={listRef}
      onDragOver={onDragOver}
      onDragLeave={() => setDropIndex(null)}
      onDrop={onDrop}
      title={label}
      className={`flex h-[calc(100%-6px)] min-w-12 items-center gap-1 rounded-lg border border-dashed px-1 ${justify} ${className}`}
      style={{ borderColor: "color-mix(in srgb, var(--color-accent) 55%, transparent)" }}
    >
      {items.map((item, index) => (
        <div key={item.id} className="flex items-center gap-1">
          {dropIndex === index && marker}
          <div
            data-chip
            draggable
            onDragStart={(event) => {
              event.dataTransfer.setData(DRAG_TYPE, JSON.stringify({ from: zone, id: item.id }));
              event.dataTransfer.effectAllowed = "move";
            }}
            className="flex cursor-grab items-center gap-1 rounded-md bg-white/[.07] py-0.5 ps-1 pe-0.5 active:cursor-grabbing"
          >
            <div className="pointer-events-none flex max-w-56 items-center overflow-hidden">{renderWidget(item)}</div>
            <button
              type="button"
              aria-label={`הסרת ${widgetLabel(item.widget)}`}
              onClick={() => void saveConfig(removeWidget(config, zone, item.id))}
              className="flex h-5 w-5 items-center justify-center rounded-full bg-white/15 text-[11px] hover:bg-white/30"
            >
              ×
            </button>
          </div>
        </div>
      ))}
      {dropIndex === items.length && marker}
      <button
        type="button"
        aria-label={`הוספת ווידג'ט ל${label}`}
        onClick={() => void openAddMenu()}
        className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md border border-dashed border-white/30 text-[15px] hover:bg-white/10"
      >
        +
      </button>
    </div>
  );
}
