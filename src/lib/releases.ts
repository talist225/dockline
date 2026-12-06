/** New versions are published as GitHub releases with the installer attached. */
export const REPO = "talist225/dockline";
export const RELEASES_URL = `https://github.com/${REPO}/releases/latest`;

export type Release = { version: string; url: string };

/** "v0.14.0" -> [0, 14, 0] */
function parts(version: string): number[] {
  return version
    .replace(/^v/i, "")
    .split(/[.-]/)
    .slice(0, 3)
    .map((p) => Number.parseInt(p, 10) || 0);
}

export function isNewer(candidate: string, current: string): boolean {
  const a = parts(candidate);
  const b = parts(current);
  for (let i = 0; i < 3; i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  }
  return false;
}

/** The latest published release, or null when offline or there is none yet. */
export async function latestRelease(): Promise<Release | null> {
  try {
    const response = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!response.ok) return null;
    const data = (await response.json()) as { tag_name?: string; html_url?: string };
    if (!data.tag_name) return null;
    return { version: data.tag_name.replace(/^v/i, ""), url: data.html_url ?? RELEASES_URL };
  } catch {
    return null;
  }
}
