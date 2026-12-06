import type { MouseEvent } from "react";
import { Menu } from "@tauri-apps/api/menu";
import { native } from "../lib/native";
import { openSettings } from "../lib/bar";

/** Right-click on an empty part of a bar. */
export function barMenuHandler(startEditing: () => void) {
  return async (event: MouseEvent) => {
    event.preventDefault();
    const menu = await Menu.new({
      items: [
        { id: "edit", text: "מצב עריכה", action: startEditing },
        { id: "settings", text: "הגדרות…", action: () => void openSettings() },
        { item: "Separator" },
        { id: "quit", text: "יציאה וחזרה לשורת המשימות של Windows", action: () => void native.quit() },
      ],
    });
    await menu.popup();
  };
}
