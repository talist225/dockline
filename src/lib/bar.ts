import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { saveConfig, type Config } from "./config";

export type Identity = { kind: "top" | "dock"; monitor: string; primary: boolean };

/** Which bar this window is, and on which monitor. */
export function useIdentity(): Identity | null {
  const [identity, setIdentity] = useState<Identity | null>(null);
  useEffect(() => {
    let tries = 0;
    let timer = 0;
    // The window can load a moment before Rust has registered it.
    const ask = () => {
      invoke<Identity | null>("bar_identity")
        .then((found) => {
          if (found) setIdentity(found);
          else if (tries++ < 20) timer = window.setTimeout(ask, 100);
        })
        .catch(() => {});
    };
    ask();
    return () => window.clearTimeout(timer);
  }, []);
  return identity;
}

/**
 * Edit mode is shared by every bar on every monitor. "Cancel" restores the
 * settings as they were when editing started.
 */
export function useEditMode(config: Config | null) {
  const [editing, setEditing] = useState(false);
  const snapshot = useRef<Config | null>(null);
  const configRef = useRef(config);
  configRef.current = config;

  useEffect(() => {
    const unlisten = listen<boolean>("edit-mode", (event) => {
      if (event.payload) snapshot.current = configRef.current ? structuredClone(configRef.current) : null;
      setEditing(event.payload);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  const start = useCallback(() => void invoke("set_edit_mode", { on: true }), []);
  const finish = useCallback(() => void invoke("set_edit_mode", { on: false }), []);
  const cancel = useCallback(() => {
    if (snapshot.current) void saveConfig(snapshot.current);
    void invoke("set_edit_mode", { on: false });
  }, []);

  useEffect(() => {
    if (!editing) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") cancel();
      if (event.key === "Enter") finish();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [editing, cancel, finish]);

  return { editing, start, finish, cancel };
}

/** Opens the settings window, optionally at a section (e.g. "tray"). */
export const openSettings = (section?: string) => {
  // Windows of the app share localStorage; the settings window reads this.
  try {
    if (section) localStorage.setItem("settings-section", section);
  } catch {
    // Storage unavailable: it opens at the first section.
  }
  return invoke<void>("open_settings");
};
