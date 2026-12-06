/** Pinned dock entries: an app (its exe path) or a folder of apps. */
export type PinnedFolder = { id: string; name: string; apps: string[] };
export type PinnedEntry = string | PinnedFolder;

export const DEFAULT_FOLDER_NAME = "תיקייה";

export function isFolder(entry: unknown): entry is PinnedFolder {
  return (
    typeof entry === "object" &&
    entry !== null &&
    typeof (entry as PinnedFolder).id === "string" &&
    Array.isArray((entry as PinnedFolder).apps)
  );
}

export function entryKey(entry: PinnedEntry): string {
  return typeof entry === "string" ? entry : `folder:${entry.id}`;
}

/** Accepts whatever is in pinned.json and keeps only valid entries. */
export function normalize(raw: unknown): PinnedEntry[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((entry): PinnedEntry[] => {
    if (typeof entry === "string" && entry) return [entry];
    if (isFolder(entry)) {
      const apps = entry.apps.filter((a): a is string => typeof a === "string" && a.length > 0);
      if (apps.length === 0) return [];
      if (apps.length === 1) return [apps[0]];
      return [{ id: entry.id, name: typeof entry.name === "string" ? entry.name : DEFAULT_FOLDER_NAME, apps }];
    }
    return [];
  });
}

export function allPinnedApps(entries: PinnedEntry[]): Set<string> {
  const set = new Set<string>();
  for (const entry of entries) {
    if (typeof entry === "string") set.add(entry);
    else entry.apps.forEach((app) => set.add(app));
  }
  return set;
}

/** A folder left with one app turns back into that app. */
function tidy(entries: PinnedEntry[]): PinnedEntry[] {
  return entries.flatMap((entry): PinnedEntry[] => {
    if (typeof entry === "string") return [entry];
    if (entry.apps.length === 0) return [];
    if (entry.apps.length === 1) return [entry.apps[0]];
    return [entry];
  });
}

/** Remove an app from wherever it is pinned (top level or a folder). */
export function unpin(entries: PinnedEntry[], exe: string): PinnedEntry[] {
  return tidy(
    entries
      .filter((entry) => entry !== exe)
      .map((entry) => (typeof entry === "string" ? entry : { ...entry, apps: entry.apps.filter((a) => a !== exe) })),
  );
}

/** Pin an app at `index` (end by default). Already pinned apps move there. */
export function pin(entries: PinnedEntry[], exe: string, index = Infinity): PinnedEntry[] {
  const without = unpin(entries, exe);
  const at = Math.max(0, Math.min(index, without.length));
  return [...without.slice(0, at), exe, ...without.slice(at)];
}

/** Move a top-level entry (app or folder) to `index` in the original list. */
export function move(entries: PinnedEntry[], key: string, index: number): PinnedEntry[] {
  const from = entries.findIndex((entry) => entryKey(entry) === key);
  if (from === -1) return entries;
  const moving = entries[from];
  const rest = entries.filter((_, i) => i !== from);
  const at = Math.max(0, Math.min(from < index ? index - 1 : index, rest.length));
  return [...rest.slice(0, at), moving, ...rest.slice(at)];
}

/**
 * Drop app `exe` onto the entry `targetKey`: onto an app it makes a folder,
 * onto a folder it joins it.
 */
export function dropInto(entries: PinnedEntry[], exe: string, targetKey: string, newId: string): PinnedEntry[] {
  if (targetKey === exe) return entries;
  // Where the target is before `exe` is taken out, so the folder stays put.
  const targetIndex = entries.findIndex((entry) => entryKey(entry) === targetKey);
  if (targetIndex === -1) return entries;
  const target = entries[targetIndex];
  if (typeof target !== "string" && target.apps.includes(exe)) return entries;

  const without = unpin(entries, exe);
  return without.map((entry) => {
    if (entryKey(entry) !== targetKey) return entry;
    if (typeof entry === "string") return { id: newId, name: DEFAULT_FOLDER_NAME, apps: [entry, exe] };
    return { ...entry, apps: [...entry.apps, exe] };
  });
}

/** Take an app out of a folder; it lands right after the folder. */
export function removeFromFolder(entries: PinnedEntry[], folderId: string, exe: string): PinnedEntry[] {
  const next: PinnedEntry[] = [];
  for (const entry of entries) {
    if (typeof entry !== "string" && entry.id === folderId && entry.apps.includes(exe)) {
      next.push({ ...entry, apps: entry.apps.filter((a) => a !== exe) }, exe);
    } else {
      next.push(entry);
    }
  }
  return tidy(next);
}

export function renameFolder(entries: PinnedEntry[], folderId: string, name: string): PinnedEntry[] {
  const clean = name.trim() || DEFAULT_FOLDER_NAME;
  return entries.map((entry) => (typeof entry !== "string" && entry.id === folderId ? { ...entry, name: clean } : entry));
}

/** Replace a folder with its apps, in place. */
export function dissolveFolder(entries: PinnedEntry[], folderId: string): PinnedEntry[] {
  return entries.flatMap((entry) => (typeof entry !== "string" && entry.id === folderId ? entry.apps : [entry]));
}
