import { useEffect, useRef, useState } from "react";
import { useAssistant } from "../store/assistant";
import { HOLD_MS, nextState, panelPlacement, tickPositions, type PanelState } from "./adminCeremonyModel";
import "./admin-ceremony.css";

interface OrbRect { x: number; y: number; w: number; h: number }
const TICKS = tickPositions();

/** The Face ID style panel for the Administrator check. Driven only by the native `admin:ceremony` event. */
export function AdminCeremony() {
  const [state, setState] = useState<PanelState>("hidden");
  const [lit, setLit] = useState(0);
  const rectRef = useRef<OrbRect | null>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);

  const place = () => {
    const el = panelRef.current, rect = rectRef.current;
    if (!el || !rect) return;
    const p = panelPlacement(rect, window.devicePixelRatio || 1);
    el.style.setProperty("left", `${p.left}px`);
    el.style.setProperty("top", `${p.top}px`);
  };

  useEffect(() => {
    let offs: Array<() => void> = [];
    let hide: ReturnType<typeof setTimeout> | null = null;
    void (async () => {
      try {
        const { listen } = await import("@tauri-apps/api/event");
        offs.push(await listen<OrbRect>("stage:orb_rect", (e) => { if (e.payload) { rectRef.current = e.payload; place(); } }));
        offs.push(await listen<{ phase: string }>("admin:ceremony", (e) => {
          const next = nextState("hidden", e.payload?.phase ?? "");
          if (hide) clearTimeout(hide);
          place();
          setState(next);
          if (next === "scanning") { setLit(0); useAssistant.setState({ state: "thinking" }); }
          if (next === "pass" || next === "fail") {
            setLit(TICKS.length);
            hide = setTimeout(() => { setState("hidden"); setLit(0); }, HOLD_MS[next]);
          }
        }));
        const { invoke } = await import("@tauri-apps/api/core");
        const pending = await invoke<OrbRect | null>("get_pending_orb_rect");
        if (pending) { rectRef.current = pending; place(); }
      } catch { /* non-Tauri (tests): nothing to listen to */ }
    })();
    return () => { if (hide) clearTimeout(hide); offs.forEach((f) => f()); offs = []; };
  }, []);

  // The ring fills while scanning, like the reference.
  useEffect(() => {
    if (state !== "scanning") return;
    const t = setInterval(() => setLit((n) => Math.min(TICKS.length - 1, n + 1)), 1700 / TICKS.length);
    return () => clearInterval(t);
  }, [state]);

  return (
    <div className="admin-panel" ref={panelRef} data-state={state} aria-hidden="true">
      <svg viewBox="0 0 230 230">
        <g>
          {TICKS.map((t, i) => (
            <line key={i} className={i < lit ? "tk lit" : "tk"} x1={t.x1} y1={t.y1} x2={t.x2} y2={t.y2} />
          ))}
        </g>
        <g transform="translate(115 115)">
          <circle className="glyph" r="50" />
          <path className="glyph" d="M-17 -14v10M17 -14v10M2 -14v20q0 6 -7 6M-22 22q22 18 44 0" />
        </g>
      </svg>
    </div>
  );
}
