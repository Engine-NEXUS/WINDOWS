// Dev-only: the REAL orb in its REAL capsule changing into the administrator check (voice + face) and the welcome.
// No camera, no microphone: the store is driven by a timeline. Black, white and grey, green only on success.
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import "../../theme/tokens.css";
import "../../styles.css";
import { Avatar } from "../Avatar";
import { PebbleScoopFrame } from "../../stage/OrbFrame";
import { useAssistant } from "../../store/assistant";
import { NO_SIGNALS } from "../orbActivity";

type Phase = "idle" | "listening" | "scanning" | "pass" | "fail" | "welcome" | "session";
type OrbState = "idle" | "listening" | "thinking" | "speaking";
const TICKS = 60;

const css = `
.ad-stage { position: relative; width: 100%; max-width: 760px; height: 470px; margin: 0 auto; border: 1px solid rgba(255,255,255,.18); border-radius: 16px; background: #5b6678; overflow: hidden; }
.ad-capwrap { position: absolute; top: 0; left: 50%; width: 301px; height: 105px; margin-left: -150px; }
.ad-capwrap .orb-capsule { border-top: 0; border-radius: 0 0 10px 10px; transition: border-radius .5s cubic-bezier(.22,1,.36,1), width .5s, margin .5s; }
.ad-scan { position: absolute; left: 50%; top: 122px; width: 230px; height: 230px; margin-left: -115px; background: #000; border: 1px solid rgba(255,255,255,.16);
  border-radius: 52px; box-shadow: 0 10px 30px rgba(0,0,0,.45); opacity: 0; transform: translateY(-70px) scale(.35); transform-origin: 50% 0;
  transition: opacity .35s, transform .7s cubic-bezier(.22,1,.36,1); pointer-events: none; }
.ad-scan.on { opacity: 1; transform: none; }
.ad-scan svg { width: 100%; height: 100%; overflow: visible; }
.ad-tk { stroke: #3a3a3a; stroke-width: 3.2; stroke-linecap: round; transition: stroke .15s; }
.ad-tk.lit { stroke: #c9c9c9; }
.ad-glyph { fill: none; stroke: #c9c9c9; stroke-width: 3.6; stroke-linecap: round; stroke-linejoin: round; transition: stroke .3s; }
.ad-scan.scanning .ad-glyph { animation: ad-pulse 1.4s ease-in-out infinite; }
@keyframes ad-pulse { 50% { opacity: .55; } }
.ad-scan.pass .ad-tk.lit, .ad-scan.pass .ad-glyph { stroke: #86e89a; animation: none; opacity: 1; }
.ad-scan.fail .ad-tk.lit, .ad-scan.fail .ad-glyph { stroke: #7a7a7a; animation: none; opacity: 1; }
.ad-scan.fail { animation: ad-shake .45s ease-in-out; }
@keyframes ad-shake { 20%, 60% { transform: translateX(-7px); } 40%, 80% { transform: translateX(7px); } }
.ad-pills { position: absolute; left: 50%; top: 366px; transform: translateX(-50%); display: flex; gap: 10px; opacity: 0; transition: opacity .3s, gap .5s cubic-bezier(.22,1,.36,1); }
.ad-pills.on { opacity: 1; }
.ad-pills.locked { gap: 0; }
.ad-pill { display: inline-flex; gap: 8px; align-items: center; padding: 6px 12px; border: 1px solid rgba(255,255,255,.35); border-radius: 999px; font-size: 13px; color: #e8e8e8; transition: all .35s; }
.ad-pill.ok { background: #000; color: #fff; border-color: #000; }
.ad-pill i { width: 14px; height: 14px; border-radius: 50%; border: 1.5px solid currentColor; display: grid; place-items: center; font-style: normal; font-size: 10px; }
.ad-pill.ok i::after { content: "\\2713"; }
.ad-pills.locked .ad-pill:first-child { border-radius: 999px 0 0 999px; }
.ad-pills.locked .ad-pill:last-child { border-radius: 0 999px 999px 0; margin-left: -1px; }
.ad-cap { position: absolute; left: 50%; top: 116px; transform: translateX(-50%); padding: 10px 18px; background: #000; color: #fff; border: 1px solid rgba(255,255,255,.16);
  border-radius: 10px; font-weight: 600; letter-spacing: .01em; white-space: nowrap; opacity: 0; transition: opacity .4s, filter .6s; }
.ad-cap.on { opacity: 1; }
.ad-cap.gone { opacity: 0; filter: blur(8px); }
.ad-badge { position: absolute; right: 14px; top: 14px; padding: 6px 12px; border-radius: 999px; background: #000; color: #fff; font-size: 12px; opacity: 0; transform: translateY(-6px); transition: all .5s; display: flex; gap: 8px; }
.ad-badge.on { opacity: 1; transform: none; }
.ad-label { position: absolute; left: 14px; bottom: 10px; font-size: 12px; color: #f0f0f0; max-width: 56ch; }
.ad-row { display: flex; flex-wrap: wrap; gap: 8px; margin: 14px auto; max-width: 760px; align-items: center; }
.ad-row button { padding: 8px 14px; border-radius: 8px; border: 1px solid #3a3a42; background: #1e1e24; color: #fff; cursor: pointer; font: inherit; }
.ad-row button:hover { border-color: #8ab4ff; }
`;

function Demo() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [ticks, setTicks] = useState(0);
  const [pv, setPv] = useState(false);
  const [pf, setPf] = useState(false);
  const [locked, setLocked] = useState(false);
  const [text, setText] = useState("");
  const [capOn, setCapOn] = useState(false);
  const [capGone, setCapGone] = useState(false);
  const [label, setLabel] = useState("Press a button.");
  const [speed, setSpeed] = useState(1);
  const [badge, setBadge] = useState(false);
  const [style, setStyle] = useState<"capsule" | "pebble">("capsule");
  const run = useRef(0);
  const spd = useRef(1);
  spd.current = speed;

  useEffect(() => {
    useAssistant.setState({ visible: true, state: "idle", ttsActive: false, ghostActive: false, awaitingInput: false, orbSignals: { ...NO_SIGNALS } });
    const t = setInterval(() => {
      const v = 0.5 + 0.5 * Math.sin(performance.now() / 180) * Math.sin(performance.now() / 700);
      useAssistant.setState({ micLevel: v, audioVolume: v });
    }, 60);
    return () => clearInterval(t);
  }, []);

  const orb = (state: OrbState) => useAssistant.setState({ state, ttsActive: state === "speaking" });
  const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms / spd.current));

  function clearDemo() {
    run.current++;
    setPhase("idle"); setTicks(0); setPv(false); setPf(false); setLocked(false); setText(""); setCapOn(false); setCapGone(false); setBadge(false);
    orb("idle");
  }

  async function type(s: string, live: () => boolean) {
    for (let i = 1; i <= s.length; i++) { setText(s.slice(0, i)); await wait(45); if (!live()) return false; }
    return true;
  }

  async function play(voiceOk: boolean, faceOk: boolean) {
    clearDemo();
    const my = run.current;
    const live = () => my === run.current;
    setLabel("1. Orb idle in its capsule. You say: Nexus, it is me.");
    await wait(900); if (!live()) return;
    orb("listening"); setPhase("listening");
    setLabel("2. Orb listens (the voice is being checked).");
    await wait(1800); if (!live()) return;
    orb("thinking"); setPhase("scanning");
    setLabel("3. Orb switches to thinking; the Face ID panel drops out of the capsule and scans.");
    await wait(300); if (!live()) return;
    for (let i = 1; i <= TICKS; i++) { setTicks(i); await wait(1700 / TICKS); if (!live()) return; }
    await wait(300); if (!live()) return;
    if (voiceOk && faceOk) {
      setPhase("pass"); setLabel("4. Both factors passed: voice tick, face tick, then they lock together.");
      setPv(true); await wait(350); if (!live()) return;
      setPf(true); await wait(500); if (!live()) return;
      setLocked(true); await wait(800); if (!live()) return;
      setPhase("welcome"); orb("speaking");
      setLabel("5. Panel folds back up into the capsule. The orb speaks the welcome.");
      await wait(500); if (!live()) return;
      setCapOn(true);
      if (!(await type("Welcome, Administrator.", live))) return;
      await wait(1400); if (!live()) return;
      setCapGone(true); orb("idle"); await wait(700); if (!live()) return;
      setCapOn(false); setPv(false); setPf(false); setLocked(false); setPhase("session"); setBadge(true);
      setLabel("6. Orb returns to idle. The Administrator session badge stays visible.");
    } else {
      setPhase("fail");
      setLabel(voiceOk ? "4. Voice matched but face did not: shown exactly like a full failure." : "4. Nothing matched.");
      await wait(800); if (!live()) return;
      setPhase("welcome"); orb("speaking"); setCapOn(true);
      if (!(await type("Not recognised.", live))) return;
      await wait(1200); if (!live()) return;
      setCapGone(true); orb("idle"); await wait(700); if (!live()) return;
      setCapOn(false); setPhase("idle"); setTicks(0);
      setLabel("5. Back to idle. Same screen for every kind of failure.");
    }
  }

  const scanVisible = phase === "scanning" || phase === "pass" || phase === "fail";
  const scanCls = ["ad-scan", scanVisible ? "on" : "", phase === "scanning" ? "scanning" : "", phase === "pass" ? "pass" : "", phase === "fail" ? "fail" : ""].filter(Boolean).join(" ");

  return (
    <div>
      <style>{css}</style>
      <div className="ad-row">
        <button onClick={() => play(true, true)}>Play: both pass</button>
        <button onClick={() => play(true, false)}>Play: voice only</button>
        <button onClick={() => play(false, false)}>Play: nobody</button>
        <button onClick={clearDemo}>Reset</button>
        <button onClick={() => setStyle("capsule")} style={{ borderColor: style === "capsule" ? "#8ab4ff" : undefined }}>Orb background: Capsule (square)</button>
        <button onClick={() => setStyle("pebble")} style={{ borderColor: style === "pebble" ? "#8ab4ff" : undefined }}>Orb background: Pebble</button>
        <label>Speed <input type="range" min="0.5" max="2" step="0.25" value={speed} onChange={(e) => setSpeed(+e.target.value)} /> {speed}x</label>
      </div>
      <div className="ad-stage">
        <div className="ad-capwrap">
          {style === "pebble" ? (
            <PebbleScoopFrame isShown pos="top" entered dispersing={false} wakeupMode={1} />
          ) : (
            <div className="orb-capsule" style={{ width: 301, height: 105, position: "relative", display: "flex", alignItems: "center", justifyContent: "center" }}>
              <div className="orb-cradle-wrapper" style={{ position: "relative" }}>
                <div className="orb-sphere-wrapper"><Avatar entered shown /></div>
              </div>
            </div>
          )}
        </div>
        <div className={scanCls} aria-hidden="true">
          <svg viewBox="0 0 230 230">
            <g>
              {Array.from({ length: TICKS }, (_, i) => {
                const a = (i / TICKS) * 2 * Math.PI - Math.PI / 2;
                return <line key={i} className={"ad-tk" + (i < ticks ? " lit" : "")} x1={115 + 82 * Math.cos(a)} y1={115 + 82 * Math.sin(a)} x2={115 + 96 * Math.cos(a)} y2={115 + 96 * Math.sin(a)} />;
              })}
            </g>
            <g transform="translate(115 115)">
              <circle className="ad-glyph" r="50" />
              <path className="ad-glyph" d="M-17 -14v10M17 -14v10M2 -14v20q0 6 -7 6M-22 22q22 18 44 0" />
            </g>
          </svg>
        </div>
        <div className={"ad-pills" + (scanVisible ? " on" : "") + (locked ? " locked" : "")}>
          <span className={"ad-pill" + (pv ? " ok" : "")}><i />Voice</span>
          <span className={"ad-pill" + (pf ? " ok" : "")}><i />Face</span>
        </div>
        <div className={"ad-cap" + (capOn ? " on" : "") + (capGone ? " gone" : "")}>{text}</div>
        <div className={"ad-badge" + (badge ? " on" : "")}>Administrator session <b>15:00</b></div>
        <div className="ad-label">{label}</div>
      </div>
    </div>
  );
}

const root = document.getElementById("root");
if (root) createRoot(root).render(<Demo />);
