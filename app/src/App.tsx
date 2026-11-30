import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AssistantEvent, AssistantState, EVENTS, Status } from "./events";
import "./App.css";

interface LogEntry {
  id: number;
  time: string;
  kind: "wake" | "heard" | "state" | "muted" | "error";
  text: string;
}

const MAX_LOG = 200;

const STATE_LABEL: Record<AssistantState, string> = {
  loading: "Loading models",
  asleep: "Asleep",
  listening: "Listening",
  thinking: "Thinking",
  speaking: "Speaking",
};

function hint(status: Status): string {
  if (status.error) return status.error;
  if (status.muted) return "Microphone is muted.";
  const phrase = status.wake_phrase ?? "the wake phrase";
  switch (status.state) {
    case "loading":
      return "This takes a couple of seconds.";
    case "asleep":
      return `Say "${phrase}" to wake it.`;
    case "listening":
      return "Go ahead.";
    default:
      return "";
  }
}

export default function App() {
  const [status, setStatus] = useState<Status>({
    state: "loading",
    microphone: null,
    wake_phrase: null,
    muted: false,
    error: null,
  });
  const [log, setLog] = useState<LogEntry[]>([]);
  // The level changes about 15 times a second, so it is drawn directly
  // instead of re-rendering the whole window each time.
  const meter = useRef<HTMLDivElement>(null);
  const nextId = useRef(0);

  useEffect(() => {
    const append = (kind: LogEntry["kind"], text: string) => {
      const entry = { id: nextId.current++, time: new Date().toLocaleTimeString(), kind, text };
      setLog((entries) => [entry, ...entries].slice(0, MAX_LOG));
    };

    const handle = (event: AssistantEvent) => {
      switch (event.type) {
        case "mic_level":
          if (meter.current) meter.current.style.transform = `scaleX(${event.level})`;
          break;
        case "ready":
          setStatus((s) => ({ ...s, microphone: event.microphone, wake_phrase: event.wake_phrase }));
          break;
        case "state":
          setStatus((s) => ({ ...s, state: event.state }));
          append("state", STATE_LABEL[event.state]);
          break;
        case "wake":
          append("wake", event.phrase);
          break;
        case "heard":
          append("heard", event.text);
          break;
        case "muted":
          setStatus((s) => ({ ...s, muted: event.muted }));
          append("muted", event.muted ? "Muted" : "Unmuted");
          if (event.muted && meter.current) meter.current.style.transform = "scaleX(0)";
          break;
        case "error":
          setStatus((s) => ({ ...s, error: event.message }));
          append("error", event.message);
          break;
      }
    };

    // Subscribe first, then fetch the current status, so nothing is missed in between.
    const subscription = listen<AssistantEvent>(EVENTS, (e) => handle(e.payload));
    subscription.then(() => invoke<Status>("status")).then(setStatus);
    return () => {
      subscription.then((unlisten) => unlisten());
    };
  }, []);

  const indicator = status.error ? "error" : status.muted ? "muted" : status.state;

  return (
    <main>
      <section className="status" aria-live="polite">
        <div className={`orb ${indicator}`} aria-hidden="true" />
        <h1>{status.error ? "Stopped" : status.muted ? "Muted" : STATE_LABEL[status.state]}</h1>
        <p className={status.error ? "hint error-text" : "hint"}>{hint(status)}</p>
      </section>

      <section className="mic">
        <div className="mic-row">
          <span className="mic-name" title={status.microphone ?? undefined}>
            {status.microphone ?? "No microphone yet"}
          </span>
          <button
            type="button"
            aria-pressed={status.muted}
            disabled={status.error !== null}
            onClick={() => invoke("set_muted", { muted: !status.muted })}
          >
            {status.muted ? "Unmute" : "Mute"}
          </button>
        </div>
        <div className="meter" role="img" aria-label="Microphone level">
          <div className="meter-fill" ref={meter} />
        </div>
      </section>

      <section className="log">
        <h2>Activity</h2>
        {log.length === 0 ? (
          <p className="empty">Nothing yet.</p>
        ) : (
          <ol>
            {log.map((entry) => (
              <li key={entry.id} className={entry.kind}>
                <time>{entry.time}</time>
                <span className="kind">{entry.kind}</span>
                <span className="text">{entry.text}</span>
              </li>
            ))}
          </ol>
        )}
      </section>
    </main>
  );
}
