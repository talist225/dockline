import { native } from "../lib/native";

/**
 * Hover intent for the live previews: wait a moment before the first
 * preview, then switch instantly while moving along the dock.
 */
const FIRST_DELAY = 400;
let timer = 0;
let open = false;

export function hoverStart(anchorX: number, hwnds: number[]) {
  window.clearTimeout(timer);
  if (hwnds.length === 0) {
    if (open) native.popupHideSoon();
    return;
  }
  const show = () => {
    open = true;
    void native.popupPreviews(anchorX, hwnds);
  };
  if (open) {
    void native.popupKeep();
    show();
  } else {
    timer = window.setTimeout(show, FIRST_DELAY);
  }
}

export function hoverEnd() {
  window.clearTimeout(timer);
  if (open) void native.popupHideSoon();
  // If the pointer doesn't reach the popup, it closes; the next hover waits again.
  window.setTimeout(() => {
    open = false;
  }, 260);
}

export function closePopup() {
  window.clearTimeout(timer);
  open = false;
  void native.popupHide();
}

export function showFolder(anchorX: number, folder: unknown) {
  window.clearTimeout(timer);
  open = false;
  void native.popupFolder(anchorX, folder);
}
