import { useEffect, useState } from "react";
import { native } from "../lib/native";
import { isNewer, latestRelease, RELEASES_URL, type Release } from "../lib/releases";
import { Row } from "./controls";

type State = { kind: "checking" } | { kind: "current" } | { kind: "available"; release: Release } | { kind: "offline" };

/** Installed from a setup file: look for a newer release on GitHub. */
export default function UpdateCheck({ version }: { version: string | null }) {
  const [state, setState] = useState<State>({ kind: "checking" });

  const check = () => {
    if (!version) return;
    setState({ kind: "checking" });
    void latestRelease().then((release) => {
      if (!release) setState({ kind: "offline" });
      else if (isNewer(release.version, version)) setState({ kind: "available", release });
      else setState({ kind: "current" });
    });
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(check, [version]);

  const hint =
    state.kind === "available"
      ? `גרסה ${state.release.version} זמינה. מורידים את קובץ ההתקנה ומריצים אותו: ההגדרות נשמרות`
      : state.kind === "current"
        ? "זו הגרסה האחרונה"
        : state.kind === "offline"
          ? "לא הצלחנו לבדוק עכשיו. אפשר לפתוח את דף הגרסאות"
          : "בודק אם יש גרסה חדשה…";

  const button = "h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10";
  return (
    <Row label={`עדכון${version ? ` · גרסה ${version}` : ""}`} hint={hint}>
      {state.kind === "available" ? (
        <button type="button" onClick={() => void native.launch(state.release.url)} className={button}>
          הורדת הגרסה החדשה
        </button>
      ) : state.kind === "offline" ? (
        <button type="button" onClick={() => void native.launch(RELEASES_URL)} className={button}>
          דף הגרסאות
        </button>
      ) : (
        <button type="button" onClick={check} disabled={state.kind === "checking"} className={`${button} disabled:opacity-40`}>
          בדיקה שוב
        </button>
      )}
    </Row>
  );
}
