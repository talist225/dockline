import { HANDLE_ITEMS, type Config, type HandleItem } from "../lib/config";
import { Toggle } from "./controls";

/**
 * What the collapsed handle shows, and in what order. At least one item
 * always stays on.
 */
export default function HandleItemsEditor({ config, update }: { config: Config; update: (next: Config) => void }) {
  const chosen: HandleItem[] = config.topBar.handleItems?.length ? config.topBar.handleItems : ["clock"];
  const set = (items: HandleItem[]) => update({ ...config, topBar: { ...config.topBar, handleItems: items } });

  const toggle = (id: HandleItem, on: boolean) => {
    if (on) set([...chosen, id]);
    else if (chosen.length > 1) set(chosen.filter((item) => item !== id));
  };
  const move = (id: HandleItem, step: -1 | 1) => {
    const index = chosen.indexOf(id);
    const target = index + step;
    if (index < 0 || target < 0 || target >= chosen.length) return;
    const next = [...chosen];
    [next[index], next[target]] = [next[target], next[index]];
    set(next);
  };

  // Chosen items first, in their order; then the rest.
  const ordered = [
    ...chosen.map((id) => HANDLE_ITEMS.find((item) => item.id === id)!).filter(Boolean),
    ...HANDLE_ITEMS.filter((item) => !chosen.includes(item.id)),
  ];

  return (
    <div className="border-b border-white/[.06] px-5 py-4">
      <div className="mb-1 text-[14px] font-semibold">מה מוצג בידית</div>
      <div className="mb-3 text-[12px] text-muted">הידית מתרחבת לפי מה שבחרת. ריחוף עליה פותח את הפאנל המלא</div>
      <div className="flex flex-col gap-1.5">
        {ordered.map((item) => {
          const on = chosen.includes(item.id);
          const index = chosen.indexOf(item.id);
          return (
            <div key={item.id} className="flex items-center gap-3 rounded-lg bg-white/[.03] px-3 py-2">
              <div className="flex min-w-0 flex-1 flex-col">
                <span className="text-[13px]">{item.label}</span>
                <span className="text-[11px] text-muted">{item.hint}</span>
              </div>
              {on && (
                <div className="flex gap-1">
                  <button
                    type="button"
                    aria-label={`${item.label} קודם`}
                    disabled={index === 0}
                    onClick={() => move(item.id, -1)}
                    className="h-7 w-7 rounded-md border border-white/10 text-[12px] hover:bg-white/10 disabled:opacity-30"
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    aria-label={`${item.label} אחר כך`}
                    disabled={index === chosen.length - 1}
                    onClick={() => move(item.id, 1)}
                    className="h-7 w-7 rounded-md border border-white/10 text-[12px] hover:bg-white/10 disabled:opacity-30"
                  >
                    ↓
                  </button>
                </div>
              )}
              <Toggle checked={on} onChange={(value) => toggle(item.id, value)} label={item.label} />
            </div>
          );
        })}
      </div>
    </div>
  );
}
