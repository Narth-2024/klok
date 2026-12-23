import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

import { ClockFace } from "./components/ClockFace";
import { resolveLocalTimezone } from "./lib/time";

interface ClockDto {
  utcIso: string;
  localIso: string;
  localDate: string;
  localTime: string;
  weekdayIso: number;
  timezoneId: string;
  utcOffsetSeconds: number;
  unixTimestampMs: number;
}

type BackendStatus = "connecting" | "connected" | "unavailable";

const STATUS_LABEL: Record<BackendStatus, string> = {
  connecting: "conectando ao núcleo",
  connected: "núcleo Rust conectado",
  unavailable: "modo navegador",
};

const MODULES = [
  {
    index: "01",
    title: "Alarmes",
    description: "Recorrência semanal, snooze e som local.",
    phase: "Fase 1",
  },
  {
    index: "02",
    title: "Timer",
    description: "Contagem regressiva com relógio monotônico.",
    phase: "Fase 1",
  },
  {
    index: "03",
    title: "Cronômetro",
    description: "Voltas, parciais e estado persistente.",
    phase: "Fase 1",
  },
  {
    index: "04",
    title: "Biblioteca",
    description: "Músicas locais, playlists e pré-escuta.",
    phase: "Fase 3",
  },
] as const;

export function App() {
  const [now, setNow] = useState(() => new Date());
  const [status, setStatus] = useState<BackendStatus>("connecting");
  const [backend, setBackend] = useState<ClockDto | null>(null);

  useEffect(() => {
    // Re-read the system clock on every tick instead of accumulating seconds.
    const timer = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    let cancelled = false;

    const loadBackendSnapshot = async () => {
      try {
        const snapshot = await invoke<ClockDto>("clock_get_current");
        if (!cancelled) {
          setBackend(snapshot);
          setStatus("connected");
        }
      } catch {
        if (!cancelled) {
          setBackend(null);
          setStatus("unavailable");
        }
      }
    };

    void loadBackendSnapshot();
    const refresh = window.setInterval(() => void loadBackendSnapshot(), 30_000);

    return () => {
      cancelled = true;
      window.clearInterval(refresh);
    };
  }, []);

  const timezoneId = backend?.timezoneId ?? resolveLocalTimezone();
  const offsetSeconds = -now.getTimezoneOffset() * 60;

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand" aria-label="Klok">
          KLOK<span className="brand__dot">.</span>
        </div>
        <div className="topbar__meta">
          <span className={`status status--${status}`}>{STATUS_LABEL[status]}</span>
          <span className="version">v0.1.0</span>
        </div>
      </header>

      <main className="main">
        <ClockFace
          now={now}
          timezoneId={timezoneId}
          offsetSeconds={offsetSeconds}
          showSeconds
        />

        <div className="module-grid" aria-label="Módulos planejados">
          {MODULES.map((module) => (
            <article className="module-card" key={module.index}>
              <div className="module-card__header">
                <span className="module-card__index">{module.index}</span>
                <span className="module-card__phase">{module.phase}</span>
              </div>
              <h2>{module.title}</h2>
              <p>{module.description}</p>
            </article>
          ))}
        </div>
      </main>

      <footer className="footer">
        <span>local-first</span>
        <span>sem conta</span>
        <span>sem nuvem</span>
      </footer>
    </div>
  );
}
