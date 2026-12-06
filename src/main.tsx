import React, { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { applyTheme, useConfig } from "./lib/config";
import { useIdentity } from "./lib/bar";
import { useSystemColors } from "./lib/system";
import TopBar from "./bars/TopBar";
import Dock from "./dock/Dock";
import Settings from "./settings/Settings";
import Popup from "./popup/Popup";
import Shelf from "./dock/Shelf";
import { blockStrayFileDrops } from "./lib/files";
import "./styles.css";

// The same page runs in every window; the label says which one it is:
// "topbar-N" / "dock-N" / "shelf-N" (one per monitor), "popup" or "settings".
const label = getCurrentWindow().label;
const kind =
  label === "settings"
    ? "settings"
    : label === "popup"
      ? "popup"
      : label.startsWith("dock")
        ? "dock"
        : label.startsWith("shelf")
          ? "shelf"
          : "top";
document.documentElement.dataset.window = kind;
blockStrayFileDrops();

// Hairlines are one screen pixel at any Windows scale (styles.css, --hair).
// Watch the scale: a window can move to a monitor with another one.
function trackHairline() {
  const dpr = window.devicePixelRatio || 1;
  document.documentElement.style.setProperty("--hair", `${1 / dpr}px`);
  window.matchMedia(`(resolution: ${dpr}dppx)`).addEventListener("change", trackHairline, { once: true });
}
trackHairline();

// A bar stepping aside (or coming back): it slides toward its screen edge,
// then Rust hides the window (bars.rs, HIDE_ANIMATION_MS).
if (kind === "dock") {
  void listen<boolean>("bar-shown", (event) => {
    const root = document.documentElement;
    if (event.payload) {
      // Paint one frame in the hidden spot, then slide in from there.
      root.dataset.away = "";
      requestAnimationFrame(() => requestAnimationFrame(() => delete root.dataset.away));
    } else {
      root.dataset.away = "";
    }
  });
}

function App() {
  const config = useConfig();
  const identity = useIdentity();
  const [blur, setBlur] = useState(true);
  const colors = useSystemColors();

  // Is Windows acrylic really behind the top bar? Ask again after changes.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      invoke<string>("bar_material").then((m) => setBlur(m === "acrylic")).catch(() => setBlur(false));
    }, 300);
    return () => window.clearTimeout(timer);
  }, [config?.theme.material, config?.theme.appearance, colors?.light]);

  useEffect(() => {
    if (config) applyTheme(config, kind === "top" && blur, colors);
  }, [config, blur, colors]);

  // Which screen edge this bar slides toward when it steps aside.
  useEffect(() => {
    if (!config) return;
    const edge = kind === "dock" || kind === "shelf" ? config.dock.position : config.topBar.position;
    document.documentElement.dataset.edge = edge;
  }, [config]);

  if (!config) return null;
  if (kind === "settings") return <Settings config={config} />;
  if (kind === "popup") return <Popup />;
  if (kind === "shelf") return <Shelf config={config} />;
  if (kind === "dock") return identity ? <Dock config={config} identity={identity} /> : null;
  return <TopBar config={config} />;
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
