import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { DEFAULT_LIVE, saveConfig, type Appearance, type LiveConfig, type BarStyle, type TopBarMode, type BarEdge, type Config, type Material, type MonitorMode, type ShelfStyle, type WindowsFrom } from "../lib/config";
import { native, type AppInfo } from "../lib/native";
import TraySettings from "./TraySettings";
import { useSystemColors } from "../lib/system";
import ThemePresets from "./ThemePresets";
import DesktopLayouts from "./DesktopLayouts";
import HandleItemsEditor from "./HandleItemsEditor";
import { Card, Row, Segmented, Slider, Toggle } from "./controls";
import WidgetsEditor from "./WidgetsEditor";
import UpdateCheck from "./UpdateCheck";
import DockPreview from "./DockPreview";
import AiUsageSettings from "./AiUsageSettings";

type Section = "look" | "topBar" | "ai" | "dock" | "widgets" | "tray" | "monitors" | "general";

const SECTIONS: { id: Section; label: string }[] = [
  { id: "look", label: "מראה" },
  { id: "topBar", label: "שורה עליונה" },
  { id: "ai", label: "שימוש ב-AI" },
  { id: "dock", label: "Dock" },
  { id: "widgets", label: "ווידג'טים" },
  { id: "tray", label: "מגש" },
  { id: "monitors", label: "מסכים" },
  { id: "general", label: "כללי" },
];

const ACCENTS = ["#A99BFF", "#5FD4C0", "#FF9F7A", "#7FB2FF", "#F28DB2", "#E8C468"];
const SUGGESTED_FONTS = ["Segoe UI Variable Text", "Segoe UI", "Arial", "Tahoma", "Calibri", "David", "Miriam", "Bahnschrift"];
const SUGGESTED_MONO = ["Cascadia Mono", "Cascadia Code", "Consolas", "Courier New"];

export default function Settings({ config: live }: { config: Config }) {
  const [section, setSection] = useState<Section>("look");
  const [info, setInfo] = useState<AppInfo | null>(null);
  const colors = useSystemColors();

  // Another window can ask to open a section ("בחירת סמלים…" in the tray).
  useEffect(() => {
    const take = () => {
      try {
        const asked = localStorage.getItem("settings-section");
        if (asked && SECTIONS.some((s) => s.id === asked)) setSection(asked as Section);
        localStorage.removeItem("settings-section");
      } catch {
        // No storage: stay where we are.
      }
    };
    take();
    window.addEventListener("storage", take);
    window.addEventListener("focus", take);
    return () => {
      window.removeEventListener("storage", take);
      window.removeEventListener("focus", take);
    };
  }, []);

  const refreshInfo = useCallback(() => {
    native.appInfo().then(setInfo).catch(() => {});
  }, []);
  useEffect(refreshInfo, [refreshInfo]);
  // Local copy so sliders feel instant; saved (and applied to the bars) right after.
  const [config, setConfig] = useState(live);
  const [error, setError] = useState<string | null>(null);
  const [fonts, setFonts] = useState<string[]>([]);
  const saveTimer = useRef(0);
  const editingLocally = useRef(false);

  useEffect(() => {
    if (!editingLocally.current) setConfig(live);
  }, [live]);

  useEffect(() => {
    invoke<string[]>("list_fonts").then(setFonts).catch(() => {});
    const unlisten = listen<string>("config-error", (e) => setError(e.payload));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  const update = useCallback((next: Config) => {
    setConfig(next);
    setError(null);
    editingLocally.current = true;
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      saveConfig(next)
        .catch((e) => setError(String(e)))
        .finally(() => {
          editingLocally.current = false;
        });
    }, 120);
  }, []);

  const set = <K extends keyof Config>(key: K, value: Config[K]) => update({ ...config, [key]: value });
  const theme = (patch: Partial<Config["theme"]>) => set("theme", { ...config.theme, ...patch });
  const topBar = (patch: Partial<Config["topBar"]>) => set("topBar", { ...config.topBar, ...patch });
  const activity = { ...DEFAULT_LIVE, ...config.topBar.live };
  const setLive = (patch: Partial<LiveConfig>) => topBar({ live: { ...activity, ...patch } });
  const frame = config.focusFrame ?? { enabled: true, thickness: 2 };
  const dock = (patch: Partial<Config["dock"]>) => set("dock", { ...config.dock, ...patch });

  const fontList = (current: string, suggested: string[]) => {
    const all = fonts.length > 0 ? fonts : suggested;
    return all.includes(current) ? all : [current, ...all];
  };

  return (
    <div dir="rtl" className="flex h-full bg-[#1c1a2e] text-ink">
      <nav aria-label="קטגוריות הגדרות" className="settings-nav flex w-56 shrink-0 flex-col gap-1 bg-[#17152b] px-3.5 py-6">
        <div className="flex items-center gap-2.5 px-2.5 pb-5">
          <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
            <rect x="8" y="3" width="8" height="3" rx="1.5" fill="var(--color-accent)" opacity="0.55" />
            <rect x="2.5" y="13" width="19" height="8" rx="3" fill="var(--color-accent)" opacity="0.25" />
            <rect x="4.5" y="14.5" width="4.5" height="4.5" rx="1.4" fill="var(--color-accent)" />
            <rect x="9.75" y="12.5" width="4.5" height="4.5" rx="1.4" fill="var(--color-accent)" />
            <rect x="15" y="14.5" width="4.5" height="4.5" rx="1.4" fill="var(--color-accent)" />
          </svg>
          <span className="text-[16px] font-bold" dir="ltr">
            Dockline
          </span>
        </div>
        {SECTIONS.map((s) => (
          <button
            key={s.id}
            type="button"
            onClick={() => setSection(s.id)}
            aria-current={section === s.id ? "page" : undefined}
            className={`h-10 rounded-[9px] px-3 text-start text-[14px] transition-colors ${
              section === s.id ? "settings-nav-active font-semibold text-ink" : "text-muted hover:bg-white/[.04]"
            }`}
          >
            {s.label}
          </button>
        ))}
      </nav>

      <main className="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto px-9 py-7">
        <h1 className="m-0 text-[24px] font-bold">{SECTIONS.find((s) => s.id === section)?.label}</h1>
        {error && (
          <div role="alert" className="rounded-xl border border-[#f2555a]/40 bg-[#f2555a]/10 px-4 py-3 text-[13px]">
            יש שגיאה בקובץ ההגדרות, ולכן השורות ממשיכות עם ההגדרות התקינות האחרונות: {error}
          </div>
        )}

        {section === "look" && (
          <>
            <ThemePresets config={config} apply={(patch) => theme(patch)} />
            <Card>
              <Row
                label="מצב"
                hint={
                  config.theme.appearance === "auto"
                    ? "עוקב אחרי Windows: בהיר כש-Windows בהיר, כהה כשהוא כהה"
                    : "השורות והחלונות הקטנים. חלון ההגדרות נשאר כהה"
                }
              >
                <Segmented<Appearance>
                  label="מצב בהיר או כהה"
                  value={config.theme.appearance ?? "dark"}
                  onChange={(appearance) => theme({ appearance })}
                  options={[
                    { value: "dark", label: "כהה" },
                    { value: "light", label: "בהיר" },
                    { value: "auto", label: "לפי Windows" },
                  ]}
                />
              </Row>
              <Row
                label="צבע ההדגשה של Windows"
                hint={
                  config.theme.accentSource === "windows"
                    ? "הצבע מגיע מ-Windows. כשב-Windows נבחר צבע אוטומטי, הוא נלקח מהטפט"
                    : "במקום הצבע שבחרת כאן"
                }
              >
                {config.theme.accentSource === "windows" && colors && (
                  <span className="h-7 w-7 rounded-full" style={{ background: colors.accentOnDark }} aria-hidden="true" />
                )}
                <Toggle
                  checked={config.theme.accentSource === "windows"}
                  onChange={(on) => theme({ accentSource: on ? "windows" : "custom" })}
                  label="צבע ההדגשה של Windows"
                />
              </Row>
              {config.theme.accentSource !== "windows" && (
              <Row label="צבע הדגשה" hint="פוקוס, כפתור התחלה, סימונים">
                {ACCENTS.map((color) => (
                  <button
                    key={color}
                    type="button"
                    aria-label={color}
                    onClick={() => theme({ accent: color })}
                    className="h-7 w-7 rounded-full"
                    style={{
                      background: color,
                      outline: config.theme.accent.toUpperCase() === color ? "2px solid #f1effa" : "none",
                      outlineOffset: 2,
                    }}
                  />
                ))}
                <input
                  type="color"
                  aria-label="צבע אחר"
                  value={config.theme.accent.slice(0, 7)}
                  onChange={(e) => theme({ accent: e.target.value.toUpperCase() })}
                  className="h-8 w-10 cursor-pointer rounded border-0 bg-transparent"
                />
              </Row>
              )}
              <Row label="רקע השורה העליונה" hint="Acrylic: טשטוש של Windows מאחורי השורה">
                <Segmented<Material>
                  label="רקע השורה העליונה"
                  value={config.theme.material}
                  onChange={(material) => theme({ material })}
                  options={[
                    { value: "acrylic", label: "Acrylic" },
                    { value: "solid", label: "אטום" },
                  ]}
                />
              </Row>
              <Row label="גוון השורה העליונה" hint="כמה כהה הזכוכית" htmlFor="bar-opacity">
                <Slider id="bar-opacity" value={config.theme.barOpacity * 100} min={0} max={100} unit="%" onChange={(v) => theme({ barOpacity: v / 100 })} />
              </Row>
              <Row label="אטימות ה-dock" htmlFor="dock-opacity">
                <Slider id="dock-opacity" value={config.theme.dockOpacity * 100} min={20} max={100} unit="%" onChange={(v) => theme({ dockOpacity: v / 100 })} />
              </Row>
              <Row label="עיגול פינות" hint="של ה-dock, ושל השורה העליונה כשהיא אטומה" htmlFor="radius">
                <Slider id="radius" value={config.theme.radius} min={0} max={32} unit="px" onChange={(radius) => theme({ radius })} />
              </Row>
            </Card>
            <Card title="החלון הפעיל">
              <Row label="הדגשת החלון הפעיל" hint="מסגרת דקה בצבע ההדגשה סביב החלון שעובדים בו. לא על חלון מוגדל או במסך מלא">
                <Toggle
                  label="הדגשת החלון הפעיל"
                  checked={frame.enabled}
                  onChange={(enabled) => set("focusFrame", { ...frame, enabled })}
                />
              </Row>
              {frame.enabled && (
                <Row label="עובי" htmlFor="focus-thickness">
                  <Slider
                    id="focus-thickness"
                    value={frame.thickness}
                    min={1}
                    max={6}
                    unit="px"
                    onChange={(thickness) => set("focusFrame", { ...frame, thickness })}
                  />
                </Row>
              )}
            </Card>
            <Card title="גופנים">
              <Row label="גופן ממשק" htmlFor="font">
                <select
                  id="font"
                  value={config.theme.font}
                  onChange={(e) => theme({ font: e.target.value })}
                  className="h-9 w-64 rounded-lg border border-white/10 bg-[#24223a] px-3 text-[13px]"
                >
                  {fontList(config.theme.font, SUGGESTED_FONTS).map((f) => (
                    <option key={f} value={f}>
                      {f}
                    </option>
                  ))}
                </select>
              </Row>
              <Row label="גופן לשעון ולמספרים" htmlFor="mono-font">
                <select
                  id="mono-font"
                  value={config.theme.monoFont}
                  onChange={(e) => theme({ monoFont: e.target.value })}
                  className="h-9 w-64 rounded-lg border border-white/10 bg-[#24223a] px-3 text-[13px]"
                >
                  {fontList(config.theme.monoFont, SUGGESTED_MONO).map((f) => (
                    <option key={f} value={f}>
                      {f}
                    </option>
                  ))}
                </select>
              </Row>
            </Card>
          </>
        )}

        {section === "topBar" && (
          <Card>
            <Row label="הצגת השורה העליונה">
              <Toggle label="הצגת השורה העליונה" checked={config.topBar.enabled} onChange={(enabled) => topBar({ enabled })} />
            </Row>
            <Row
              label="תצוגה"
              hint={
                config.topBar.mode === "collapsed"
                  ? "ידית קטנה עם שעון. ריחוף עליה פותח פאנל עם כל מה שבשורה. לא תופסת מקום בקצה המסך"
                  : "שורה מלאה לרוחב המסך"
              }
            >
              <Segmented<TopBarMode>
                label="תצוגת השורה העליונה"
                value={config.topBar.mode}
                onChange={(mode) => topBar({ mode })}
                options={[
                  { value: "bar", label: "שורה מלאה" },
                  { value: "collapsed", label: "ממוזערת" },
                ]}
              />
            </Row>
            {config.topBar.mode === "collapsed" && (
              <Row
                label="הסתרה"
                hint={
                  (config.topBar.hideMode ?? "overlap") === "overlap"
                    ? config.dock.enabled && config.dock.position === config.topBar.position
                      ? "כשחלון מוגדל מגיע ל-dock הוא נמצא מתחת לאי, אז האי מפנה לו מקום. מניחים את העכבר על המקום של האי או על ה-dock שמתחתיו והוא חוזר"
                      : "כשחלון מגיע לראש המסך, הידית מחליקה למעלה ומפנה לו מקום. מניחים את העכבר על קצה המסך והיא חוזרת"
                    : config.topBar.hideMode === "always"
                      ? "הידית מוסתרת עד שמניחים את העכבר על קצה המסך"
                      : "הידית תמיד גלויה, גם מעל חלונות"
                }
              >
                <Segmented<"never" | "overlap" | "always">
                  label="מתי הידית מוסתרת"
                  value={config.topBar.hideMode ?? "overlap"}
                  onChange={(hideMode) => topBar({ hideMode })}
                  options={[
                    { value: "never", label: "אף פעם" },
                    { value: "overlap", label: "כשחלון מתחתיה" },
                    { value: "always", label: "תמיד" },
                  ]}
                />
              </Row>
            )}
            {config.topBar.mode === "collapsed" && <HandleItemsEditor config={config} update={update} />}
            {config.topBar.mode === "bar" && (
              <Row label="סגנון" hint="איים: כל אזור צף כגלולה נפרדת, עם רווחים ביניהם">
                <Segmented<BarStyle>
                  label="סגנון השורה העליונה"
                  value={config.topBar.style}
                  onChange={(style) => topBar({ style })}
                  options={[
                    { value: "strip", label: "פס אחד" },
                    { value: "islands", label: "איים" },
                  ]}
                />
              </Row>
            )}
            <Row label="מיקום" hint="אם גם ה-dock באותו צד, השורה צמודה לקצה וה-dock מעליה">
              <Segmented<BarEdge>
                label="מיקום השורה העליונה"
                value={config.topBar.position}
                onChange={(position) => topBar({ position })}
                options={[
                  { value: "top", label: "למעלה" },
                  { value: "bottom", label: "למטה" },
                ]}
              />
            </Row>
            {config.topBar.mode !== "collapsed" && (
            <>
            <Row label="גובה" htmlFor="top-height">
              <Slider id="top-height" value={config.topBar.height} min={28} max={64} unit="px" onChange={(height) => topBar({ height })} />
            </Row>
            <Row label="רווח מקצה המסך" htmlFor="top-margin">
              <Slider id="top-margin" value={config.topBar.margin} min={0} max={24} unit="px" onChange={(margin) => topBar({ margin })} />
            </Row>
            </>
            )}
          </Card>
        )}
        {section === "topBar" && config.topBar.mode === "collapsed" && (
          <Card title="פעילות חיה">
            <Row label="מצלמה ומיקרופון" hint="נקודה ירוקה כשאפליקציה משתמשת במצלמה, כתומה למיקרופון, ושם האפליקציה כשזה מתחיל">
              <Toggle label="מצלמה ומיקרופון" checked={activity.privacy} onChange={(privacy) => setLive({ privacy })} />
            </Row>
            <Row label="טעינה" hint="כשמחברים או מנתקים את המטען">
              <Toggle label="טעינה" checked={activity.power} onChange={(power) => setLive({ power })} />
            </Row>
            <Row label="העתקה" hint="מה הועתק: טקסט, תמונה או קבצים. התוכן עצמו לא נקרא, והעתקות ממנהלי סיסמאות לא מוצגות">
              <Toggle label="העתקה" checked={activity.copy} onChange={(copy) => setLive({ copy })} />
            </Row>
            <Row label="עוצמת שמע" hint="פס עוצמה בזמן גלילה על האי">
              <Toggle label="עוצמת שמע" checked={activity.volume} onChange={(volume) => setLive({ volume })} />
            </Row>
            <Row label="לחזור לרגע" hint="כשהאי זז הצידה בגלל חלון, הוא חוזר לרגע כדי להראות מה קרה. לא מעל משחק או וידאו במסך מלא">
              <Toggle label="לחזור לרגע" checked={activity.peek} onChange={(peek) => setLive({ peek })} />
            </Row>
          </Card>
        )}

        {section === "dock" && (
          <Card>
            <DockPreview config={config} />
            <Row label="הצגת ה-dock">
              <Toggle label="הצגת ה-dock" checked={config.dock.enabled} onChange={(enabled) => dock({ enabled })} />
            </Row>
            <Row
              label="הסתרה"
              hint={
                config.dock.hideMode === "overlap"
                  ? "חלונות מוגדלים מקבלים את כל המסך וה-dock יורד כשהוא מכוסה. מניחים את העכבר על קצה המסך והוא חוזר"
                  : config.dock.hideMode === "always"
                    ? "ה-dock מוסתר וחלונות מקבלים את כל המסך. מניחים את העכבר על קצה המסך והוא מופיע"
                    : "ה-dock תמיד גלוי, וחלונות מוגדלים נעצרים מעליו כך ששום כפתור לא מוסתר"
              }
            >
              <Segmented<"never" | "overlap" | "always">
                label="מתי ה-dock מוסתר"
                value={config.dock.hideMode ?? "never"}
                onChange={(hideMode) => dock({ hideMode })}
                options={[
                  { value: "never", label: "אף פעם" },
                  { value: "overlap", label: "כשחלון מכסה" },
                  { value: "always", label: "תמיד" },
                ]}
              />
            </Row>
            <Row
              label="הרצועה שליד ה-dock"
              hint={
                config.dock.shelf === "off"
                  ? "רואים את הרקע של שולחן העבודה כמו שהוא"
                  : "דעיכה נקייה: כהה בקצה המסך ושקופה לגמרי איפה שהחלונות נגמרים"
              }
            >
              <Segmented<ShelfStyle>
                label="מה ממלא את הרצועה שליד ה-dock"
                value={config.dock.shelf === "off" ? "off" : "fade"}
                onChange={(shelf) => dock({ shelf })}
                options={[
                  { value: "fade", label: "דעיכה" },
                  { value: "off", label: "בלי" },
                ]}
              />
            </Row>
            <Row label="מיקום">
              <Segmented<BarEdge>
                label="מיקום ה-dock"
                value={config.dock.position}
                onChange={(position) => dock({ position })}
                options={[
                  { value: "bottom", label: "למטה" },
                  { value: "top", label: "למעלה" },
                ]}
              />
            </Row>
            <Row label="גודל אייקונים" htmlFor="icon-size">
              <Slider id="icon-size" value={config.dock.iconSize} min={28} max={72} unit="px" onChange={(iconSize) => dock({ iconSize })} />
            </Row>
            <Row label="הגדלה בריחוף" hint="100% = בלי הגדלה" htmlFor="hover-scale">
              <Slider
                id="hover-scale"
                value={Math.round(config.dock.hoverScale * 100)}
                min={100}
                max={160}
                unit="%"
                onChange={(v) => dock({ hoverScale: v / 100 })}
              />
            </Row>
            <Row label="רווח מתחתית המסך" htmlFor="dock-margin">
              <Slider id="dock-margin" value={config.dock.margin} min={0} max={24} unit="px" onChange={(margin) => dock({ margin })} />
            </Row>
            <Row label="אילו חלונות מוצגים" hint="בכל dock, או רק החלונות שעל אותו מסך">
              <Segmented<WindowsFrom>
                label="אילו חלונות מוצגים"
                value={config.dock.windowsFrom}
                onChange={(windowsFrom) => dock({ windowsFrom })}
                options={[
                  { value: "all", label: "כל החלונות" },
                  { value: "monitor", label: "רק מהמסך הזה" },
                ]}
              />
            </Row>
            <Row
              label="קיצורי Win ומספר"
              hint="Win+1 עד Win+0 פותחים את האפליקציות לפי הסדר ב-Dock, ו-Shift מוסיף חלון חדש. החזקת Win מציגה את המספרים"
            >
              <Toggle
                checked={config.dock.shortcuts ?? true}
                onChange={(shortcuts) => dock({ shortcuts })}
                label="קיצורי Win ומספר"
              />
            </Row>
          </Card>
        )}

        {section === "ai" && <AiUsageSettings config={config} update={update} />}
        {section === "widgets" && <WidgetsEditor config={config} update={update} />}

        {section === "monitors" && (
          <Card>
            <Row label="היכן מוצגות השורות" hint="השורה העליונה וה-dock">
              <Segmented<MonitorMode>
                label="היכן מוצגות השורות"
                value={config.monitors}
                onChange={(monitors) => set("monitors", monitors)}
                options={[
                  { value: "all", label: "בכל המסכים" },
                  { value: "primary", label: "רק במסך הראשי" },
                ]}
              />
            </Row>
          </Card>
        )}

        {section === "tray" && <TraySettings config={config} update={update} />}

        {section === "general" && (
          <>
          <Card>
            <Row
              label="סמלי שולחן העבודה לא זזים"
              hint={
                (config.keepDesktop ?? false)
                  ? "נשמר בדיוק השטח של שורת המשימות של Windows. ה-Dock גבוה ממנו, ולכן הוא עלול לכסות את תחתית החלונות"
                  : "ה-Dock שומר לעצמו מקום לפי הגובה שלו, וחלונות נעצרים מעליו. Windows עלול להזיז סמלים פעם אחת"
              }
            >
              <Toggle
                checked={config.keepDesktop ?? false}
                onChange={(keepDesktop) => update({ ...config, keepDesktop })}
                label="סמלי שולחן העבודה לא זזים"
              />
            </Row>
            <Row
              label="הפעלה עם Windows"
              hint={
                info?.autostart && !info.autostartHere
                  ? "מוגדר לגרסה אחרת של התוכנה. הפעלה מחדש של המתג תעביר אותו לגרסה הזו"
                  : "השורות עולות אוטומטית כשנכנסים למחשב"
              }
            >
              <Toggle
                checked={!!info?.autostart && info.autostartHere}
                onChange={(on) => void native.setAutostart(on).then(refreshInfo).catch((e) => setError(String(e)))}
                label="הפעלה עם Windows"
              />
            </Row>
            {info?.sourceDir ? (
              <Row
                label={`עדכון · גרסה ${info.version}`}
                hint={`בונה ומתקין מחדש מהקוד שבתיקייה ${info.sourceDir}. השורות ייסגרו ויחזרו בסוף`}
              >
                <button
                  type="button"
                  onClick={() => void native.runUpdate().catch((e) => setError(String(e)))}
                  className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10"
                >
                  עדכון עכשיו
                </button>
              </Row>
            ) : (
              <UpdateCheck version={info?.version ?? null} />
            )}
            <Row label="קובץ ההגדרות" hint="config.json. שינויים בו מופיעים מיד על השורות">
              <button type="button" onClick={() => void invoke("open_config_file")} className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10">
                פתיחת הקובץ
              </button>
            </Row>
            <Row label="מצב עריכה" hint="גרירת ווידג'טים ישירות על השורות">
              <button type="button" onClick={() => void invoke("set_edit_mode", { on: true })} className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10">
                כניסה למצב עריכה
              </button>
            </Row>
            <Row label="איפוס" hint="חזרה להגדרות ברירת המחדל">
              <button
                type="button"
                onClick={() => {
                  if (window.confirm("לאפס את כל ההגדרות לברירת המחדל?")) void invoke("reset_config");
                }}
                className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10"
              >
                איפוס הגדרות
              </button>
            </Row>
            <Row label="יציאה" hint="סוגר את השורות ומחזיר את שורת המשימות של Windows">
              <button type="button" onClick={() => void native.quit()} className="h-9 rounded-lg border border-[#f2555a]/50 px-4 text-[13px] text-[#ff9a9e] hover:bg-[#f2555a]/10">
                יציאה
              </button>
            </Row>
          </Card>
          <DesktopLayouts />
          </>
        )}
      </main>
    </div>
  );
}
