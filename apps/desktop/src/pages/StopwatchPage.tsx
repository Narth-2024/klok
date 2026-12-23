import { useCallback, useEffect, useRef, useState } from "react";

import { Button, ErrorBanner, Icon, LoadingState, SectionHeader } from "../components/Ui";
import {
  errorMessage,
  getStopwatch,
  lapStopwatch,
  resetStopwatch,
  startStopwatch,
  stopStopwatch,
  type StopwatchDto,
} from "../lib/api";
import { formatDuration } from "../lib/format";

const EMPTY: StopwatchDto = {
  state: "idle",
  elapsedMs: 0,
  currentLapMs: 0,
  lapsMs: [],
};

export function StopwatchPage() {
  const [stopwatch, setStopwatch] = useState<StopwatchDto>(EMPTY);
  const [anchorAt, setAnchorAt] = useState(() => Date.now());
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const load = useCallback(async () => {
    try {
      const data = await getStopwatch();
      if (!mounted.current) return;
      setStopwatch(data);
      setAnchorAt(Date.now());
      setNowMs(Date.now());
      setError(null);
    } catch (caught) {
      if (!mounted.current) return;
      setError(errorMessage(caught));
    } finally {
      if (mounted.current) setLoading(false);
    }
  }, []);

  const reloadWithSpinner = useCallback(async () => {
    setLoading(true);
    await load();
  }, [load]);

  useEffect(() => {
    let cancelled = false;
    getStopwatch()
      .then((data) => {
        if (cancelled) return;
        setStopwatch(data);
        setAnchorAt(Date.now());
        setNowMs(Date.now());
        setError(null);
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setError(errorMessage(caught));
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (stopwatch.state !== "running") return;
    const interval = window.setInterval(() => setNowMs(Date.now()), 30);
    return () => window.clearInterval(interval);
  }, [stopwatch.state]);

  const run = async (action: () => Promise<StopwatchDto>) => {
    setError(null);
    setBusy(true);
    try {
      const data = await action();
      if (!mounted.current) return;
      setStopwatch(data);
      setAnchorAt(Date.now());
      setNowMs(Date.now());
    } catch (caught) {
      if (mounted.current) setError(errorMessage(caught));
    } finally {
      if (mounted.current) setBusy(false);
    }
  };

  const elapsed =
    stopwatch.state === "running"
      ? stopwatch.elapsedMs + Math.max(0, nowMs - anchorAt)
      : stopwatch.elapsedMs;
  const lapsTotal = stopwatch.lapsMs.reduce((sum, lap) => sum + lap, 0);
  const currentLap = Math.max(0, elapsed - lapsTotal);

  return (
    <div className="page">
      <SectionHeader
        eyebrow="Cronômetro"
        title="Meça voltas com precisão monotônica"
        description="O tempo continua correto mesmo se você trocar de tela ou o relógio do sistema mudar."
      />

      {error ? <ErrorBanner message={error} onRetry={() => void reloadWithSpinner()} /> : null}

      {loading ? (
        <LoadingState label="Carregando cronômetro…" />
      ) : (
        <div className="stopwatch-layout">
          <section className="panel stopwatch-panel" aria-label="Cronômetro">
            <div className="stopwatch-panel__status">
              <span
                className={`status-dot ${stopwatch.state === "running" ? "status-dot--live" : ""}`}
                aria-hidden="true"
              />
              {stopwatch.state === "running"
                ? "Em execução"
                : stopwatch.state === "paused"
                  ? "Pausado"
                  : "Parado"}
            </div>
            <p className="stopwatch-time" data-testid="stopwatch-time">
              {formatDuration(elapsed, true)}
            </p>
            <p className="stopwatch-current-lap">
              <Icon name="stopwatch" size={15} /> Volta atual:{" "}
              <strong>{formatDuration(currentLap, true)}</strong>
            </p>

            <div className="stopwatch-actions">
              {stopwatch.state === "running" ? (
                <>
                  <Button
                    variant="secondary"
                    icon="plus"
                    disabled={busy}
                    onClick={() => void run(lapStopwatch)}
                  >
                    Registrar volta
                  </Button>
                  <Button
                    variant="primary"
                    icon="pause"
                    disabled={busy}
                    onClick={() => void run(stopStopwatch)}
                  >
                    Pausar
                  </Button>
                </>
              ) : (
                <Button
                  variant="primary"
                  icon="play"
                  disabled={busy}
                  onClick={() => void run(startStopwatch)}
                >
                  {stopwatch.state === "paused" ? "Retomar" : "Iniciar"}
                </Button>
              )}
              <Button
                variant="ghost"
                icon="refresh"
                disabled={busy || (stopwatch.state === "idle" && elapsed === 0 && stopwatch.lapsMs.length === 0)}
                onClick={() => void run(resetStopwatch)}
              >
                Resetar
              </Button>
            </div>
          </section>

          <section className="panel laps-panel" aria-label="Voltas">
            <div className="panel__top">
              <span className="eyebrow">Voltas</span>
              <span className="muted">{stopwatch.lapsMs.length} registrada(s)</span>
            </div>
            {stopwatch.lapsMs.length === 0 ? (
              <p className="muted laps-panel__empty">
                Nenhuma volta registrada. Inicie o cronômetro e use “Registrar volta”.
              </p>
            ) : (
              <ol className="laps-list">
                {stopwatch.lapsMs
                  .map((split, index) => ({
                    index: index + 1,
                    split,
                    total: stopwatch.lapsMs.slice(0, index + 1).reduce((sum, value) => sum + value, 0),
                  }))
                  .reverse()
                  .map((lap) => (
                    <li key={lap.index} className="laps-list__item">
                      <span className="laps-list__index">Volta {lap.index}</span>
                      <span className="laps-list__split">{formatDuration(lap.split, true)}</span>
                      <span className="laps-list__total">{formatDuration(lap.total, true)}</span>
                    </li>
                  ))}
              </ol>
            )}
          </section>
        </div>
      )}
    </div>
  );
}
