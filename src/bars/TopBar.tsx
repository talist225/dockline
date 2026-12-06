import { getZone, type Config, type ZoneKey } from "../lib/config";
import { useEditMode } from "../lib/bar";
import { barMenuHandler } from "./BarMenu";
import EditControls from "./EditControls";
import TopHandle from "./TopHandle";
import Zone from "./Zone";

export default function TopBar({ config }: { config: Config }) {
  const { editing, start, finish, cancel } = useEditMode(config);
  const solid = config.theme.material === "solid";

  if (config.topBar.mode === "collapsed") return <TopHandle config={config} />;

  // Islands: each zone floats as its own glass pill, with clear gaps.
  if (config.topBar.style === "islands") {
    const island = (zone: ZoneKey, label: string, align: "start" | "center" | "end", grow: boolean) => {
      const empty = getZone(config, zone).length === 0;
      if (empty && !editing) return grow ? <div className="flex-1 basis-0" /> : null;
      const justify = { start: "justify-start", center: "justify-center", end: "justify-end" }[align];
      return (
        <div className={`flex h-full min-w-0 ${justify} ${grow ? "flex-1 basis-0" : "shrink-0"}`}>
          <Zone zone={zone} label={label} align={align} config={config} editing={editing} className="glass h-full rounded-full px-2" />
        </div>
      );
    };
    return (
      <div onContextMenu={editing ? undefined : barMenuHandler(start)} className="flex h-full items-center gap-2">
        {island("topBar.start", "התחלה", "start", true)}
        {island("topBar.center", "מרכז", "center", false)}
        {island("topBar.end", "סוף", "end", true)}
        {editing && <EditControls onFinish={finish} onCancel={cancel} />}
      </div>
    );
  }

  return (
    <div
      onContextMenu={editing ? undefined : barMenuHandler(start)}
      className="glass flex h-full items-center gap-3 px-1.5"
      style={{
        // With acrylic, Windows rounds the window itself (8px).
        borderRadius: solid ? "min(var(--radius), 14px)" : "8px",
      }}
    >
      <Zone zone="topBar.start" label="התחלה" align="start" config={config} editing={editing} className="flex-1 basis-0" />
      <Zone zone="topBar.center" label="מרכז" align="center" config={config} editing={editing} className="shrink-0" />
      <Zone zone="topBar.end" label="סוף" align="end" config={config} editing={editing} className="flex-1 basis-0" />
      {editing && <EditControls onFinish={finish} onCancel={cancel} />}
    </div>
  );
}
