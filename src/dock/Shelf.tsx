import type { Config } from "../lib/config";

/**
 * The strip the dock keeps across the screen edge, beside the dock: one
 * clean fade from the edge. Rust (shelf.rs) places this window behind the
 * dock; it takes no clicks.
 */
export default function Shelf({ config }: { config: Config }) {
  return <div className="shelf" data-style={config.dock.shelf === "off" ? "off" : "fade"} aria-hidden="true" />;
}
