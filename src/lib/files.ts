import type { DragEvent } from "react";

/** Files dragged in from outside (Explorer), not one of our own drags. */
export function hasFiles(event: DragEvent | globalThis.DragEvent): boolean {
  return Array.from(event.dataTransfer?.types ?? []).includes("Files");
}

type Request = { action: "open"; key: string } | { action: "pin"; index: number };

type WebView2 = {
  postMessageWithAdditionalObjects?: (message: string, objects: FileList) => void;
};

/**
 * A page can't see where a dropped file lives, so the files go to Rust
 * through WebView2, which reads their paths (see webview_drop.rs).
 */
export function sendFiles(request: Request, files: FileList) {
  if (files.length === 0) return;
  const webview = (window as unknown as { chrome?: { webview?: WebView2 } }).chrome?.webview;
  webview?.postMessageWithAdditionalObjects?.(`taskbar-drop:${JSON.stringify(request)}`, files);
}

/**
 * Files dropped anywhere else on a bar must not open inside it (a web view
 * would navigate to the file). Call once per window.
 */
export function blockStrayFileDrops() {
  const block = (event: globalThis.DragEvent) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "none";
  };
  window.addEventListener("dragover", block);
  window.addEventListener("drop", block);
}
