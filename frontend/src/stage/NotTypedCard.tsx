import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

/** How long the card stays on screen. Under the stage's 60 s hitbox expiry; the words stay kept for ten minutes. */
export const NOT_TYPED_SHOWN_MS = 45_000;

const HITBOX_SOURCE = "not-typed";

const core = () => import("@tauri-apps/api/core");

function setHitbox(rects: Array<{ x: number; y: number; w: number; h: number }>) {
  void core()
    .then(({ invoke }) => invoke("stage_set_hitboxes", { source: HITBOX_SOURCE, rects }))
    .catch(() => {});
}

/**
 * Dictated words that could not be typed, with Copy and Type again. The stage never takes focus, so "Type again" types
 * into the app the user is in. The card is the only clickable part, and its hitbox is cleared the moment it goes.
 */
export function NotTypedCard() {
  const [text, setText] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const cardRef = useRef<HTMLDivElement | null>(null);

  const close = useCallback(() => {
    setText(null);
    setNote("");
  }, []);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    void (async () => {
      const { listen } = await import("@tauri-apps/api/event");
      const off = await listen<string>("typing:kept", (event) => {
        if (typeof event.payload === "string" && event.payload.trim()) {
          setNote("");
          setText(event.payload);
        }
      });
      if (alive) unlisten = off;
      else off();
    })().catch(() => {});
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (text === null) return;
    const timer = setTimeout(close, NOT_TYPED_SHOWN_MS);
    return () => clearTimeout(timer);
  }, [text, close]);

  // Only the card takes the mouse (physical px), and only while it is on screen.
  useLayoutEffect(() => {
    const el = cardRef.current;
    if (text === null || !el) return;
    const dpr = window.devicePixelRatio || 1;
    const r = el.getBoundingClientRect();
    const rect = {
      x: Math.round(r.left * dpr),
      y: Math.round(r.top * dpr),
      w: Math.round(r.width * dpr),
      h: Math.round(r.height * dpr),
    };
    setHitbox([rect]);
    return () => setHitbox([]);
  }, [text, note]);

  if (text === null) return null;

  return (
    <div className="not-typed-card" role="status" aria-live="polite" ref={cardRef}>
      <div className="not-typed-head">Not typed</div>
      <div className="not-typed-text">{text}</div>
      {note && <div className="not-typed-note">{note}</div>}
      <div className="not-typed-actions">
        <button
          type="button"
          onClick={() => {
            void core()
              .then(({ invoke }) => invoke("typing_kept_copy"))
              .then(() => setNote("Copied."), (e) => setNote(String(e)));
          }}
        >
          Copy
        </button>
        <button
          type="button"
          onClick={() => {
            void core()
              .then(({ invoke }) => invoke("typing_kept_type"))
              .then(close, (e) => setNote(String(e)));
          }}
        >
          Type again
        </button>
        <button
          type="button"
          onClick={() => {
            void core().then(({ invoke }) => invoke("typing_kept_dismiss")).catch(() => {});
            close();
          }}
        >
          Dismiss
        </button>
      </div>
    </div>
  );
}
