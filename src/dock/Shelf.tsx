import type { Config } from "../lib/config";

/**
 * The strip the dock keeps across the screen edge, beside the dock: a soft
 * fade with a faint glow under the dock, or tinted frosted glass. Rust
 * (shelf.rs) places this window behind the dock; it takes no clicks.
 */
export default function Shelf({ config }: { config: Config }) {
  return <div className="shelf" data-style={config.dock.shelf ?? "fade"} aria-hidden="true" />;
}
