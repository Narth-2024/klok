import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";

import {
  Badge,
  Button,
  EmptyState,
  ErrorBanner,
  IconButton,
  LoadingState,
  SectionHeader,
} from "../components/Ui";
import {
  cancelTimer,
  createTimer,
  deleteTimer,
  errorMessage,
  listTimers,
  pauseTimer,
  restartTimer,
  resumeTimer,
  startTimer,
  stopTimerAlert,
  type TimerDto,
} from "../lib/api";
import { formatDuration } from "../lib/format";

interface TimerPageProps {
  refreshSignal: number;
  maxActive: number;
  onAlertCleared: (timerId: string) => void;
}

const STATE_LABEL: Record<TimerDto["state"], string> = {
  idle: "Pronto",
  running: "Em execução",
  paused: "Pausado",
  completed: "Concluído",
  cancelled: "Cancelado",
};

const PRESETS = [
  { label: "1 min", ms: 60_000 },
  { label: "5 min", ms: 5 * 60_000 },
  { label: "10 min", ms: 10 * 60_000 },
  { label: "25 min", ms: 25 * 60_000 },
];

export function TimerPage({ refreshSignal, maxActive, onAlertCleared }: TimerPageProps) {
  const [timers, setTimers] = useState<TimerDto[]>([]);
  const [syncedAt, setSyncedAt] = useState(() => Date.now());
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [hours, setHours] = useState(0);
  const [minutes, setMinutes] = useState(5);
  const [seconds, setSeconds] = useState(0);
  const [formError, setFormError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const load = useCallback(async () => {
    try {
      const data = await listTimers();
      if (!mounted.current) return;
      setTimers(data);
      setSyncedAt(Date.now());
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
    listTimers()
      .then((data) => {
        if (cancelled) return;
        setTimers(data);
        setSyncedAt(Date.now());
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
  }, [refreshSignal]);

  useEffect(() => {
    const interval = window.setInterval(() => setNowMs(Date.now()), 100);
    return () => window.clearInterval(interval);
  }, []);

  const hasRunning = timers.some((timer) => timer.state === "running");
  useEffect(() => {
    if (!hasRunning) return;
    const interval = window.setInterval(() => void load(), 1000);
    return () => window.clearInterval(interval);
  }, [hasRunning, load]);

  const displayRemaining = (timer: TimerDto): number => {
    if (timer.state !== "running") return timer.remainingMs;
    const elapsed = Math.max(0, nowMs - syncedAt);
    return Math.max(0, timer.remainingMs - elapsed);
  };

  const run = async (
    id: string,
    action: () => Promise<unknown>,
    options: { clearsAlert?: boolean } = {},
  ) => {
    setActionError(null);
    setBusyId(id);
    try {
      await action();
      if (options.clearsAlert) onAlertCleared(id);
      await load();
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBusyId(null);
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setFormError(null);
    const durationMs =
      Math.max(0, Math.round(hours)) * 3_600_000 +
      Math.max(0, Math.round(minutes)) * 60_000 +
      Math.max(0, Math.round(seconds)) * 1000;
    if (durationMs <= 0) {
      setFormError("Defina uma duração maior que zero.");
      return;
    }
    if (durationMs > 7 * 24 * 60 * 60 * 1000) {
      setFormError("A duração máxima é de 7 dias.");
      return;
    }
    setCreating(true);
    try {
      const created = await createTimer(durationMs);
      await startTimer(created.id);
      await load();
    } catch (caught) {
      setFormError(errorMessage(caught));
    } finally {
      setCreating(false);
    }
  };

  const applyPreset = (ms: number) => {
    const totalSeconds = Math.floor(ms / 1000);
    setHours(Math.floor(totalSeconds / 3600));
    setMinutes(Math.floor((totalSeconds % 3600) / 60));
    setSeconds(totalSeconds % 60);
  };

  const activeCount = timers.filter((timer) =>
    ["idle", "running", "paused"].includes(timer.state),
  ).length;

  return (
    <div className="page">
      <SectionHeader
        eyebrow="Timer"
        title="Contagens regressivas sob controle"
        description="Vários timers independentes, pausa e retomada, com alerta sonoro ao concluir."
      />

      <section className="panel timer-create" aria-label="Criar timer">
        <div className="timer-create__presets">
          <span className="eyebrow">Presets</span>
          <div className="chip-row">
            {PRESETS.map((preset) => (
              <button
                key={preset.ms}
                type="button"
                className="chip"
                onClick={() => applyPreset(preset.ms)}
              >
                {preset.label}
              </button>
            ))}
          </div>
        </div>
        <form className="timer-create__form" onSubmit={submit} noValidate>
          <div className="duration-inputs" role="group" aria-label="Duração do timer">
            <label>
              <span>Horas</span>
              <input
                className="input"
                type="number"
                min={0}
                max={168}
                value={hours}
                onChange={(event) => setHours(Number(event.target.value))}
              />
            </label>
            <label>
              <span>Minutos</span>
              <input
                className="input"
                type="number"
                min={0}
                max={59}
                value={minutes}
                onChange={(event) => setMinutes(Number(event.target.value))}
              />
            </label>
            <label>
              <span>Segundos</span>
              <input
                className="input"
                type="number"
                min={0}
                max={59}
                value={seconds}
                onChange={(event) => setSeconds(Number(event.target.value))}
              />
            </label>
          </div>
          <Button variant="primary" icon="play" type="submit" disabled={creating}>
            {creating ? "Criando…" : "Criar e iniciar"}
          </Button>
        </form>
        <p className="hint-text">
          {activeCount} de {maxActive} timers ativos em uso.
        </p>
        {formError ? (
          <div className="inline-error" role="alert">
            {formError}
          </div>
        ) : null}
      </section>

      {error ? <ErrorBanner message={error} onRetry={() => void reloadWithSpinner()} /> : null}
      {actionError ? (
        <div className="inline-error" role="alert">
          {actionError}
        </div>
      ) : null}

      {loading && timers.length === 0 ? (
        <LoadingState label="Carregando timers…" />
      ) : timers.length === 0 ? (
        <EmptyState
          icon="timer"
          title="Nenhum timer criado"
          description="Escolha um preset ou defina uma duração para começar uma contagem regressiva."
        />
      ) : (
        <ul className="timer-list" aria-label="Timers">
          {[...timers]
            .sort((a, b) => a.updatedAt.localeCompare(b.updatedAt))
            .map((timer) => {
              const remaining = displayRemaining(timer);
              const progress =
                timer.state === "completed"
                  ? 1
                  : timer.durationMs > 0
                    ? Math.min(1, Math.max(0, 1 - remaining / timer.durationMs))
                    : 0;
              const busy = busyId === timer.id;
              const tone =
                timer.state === "running"
                  ? "good"
                  : timer.state === "completed"
                    ? "info"
                    : timer.state === "paused"
                      ? "warn"
                      : "neutral";
              return (
                <li
                  key={timer.id}
                  className={`timer-card ${timer.state === "completed" ? "timer-card--done" : ""}`}
                >
                  <div className="timer-card__head">
                    <div>
                      <Badge tone={tone}>{STATE_LABEL[timer.state]}</Badge>
                      <p className="timer-card__remaining" data-testid={`timer-remaining-${timer.id}`}>
                        {formatDuration(remaining)}
                      </p>
                      <p className="timer-card__duration">
                        Duração total: {formatDuration(timer.durationMs)}
                      </p>
                    </div>
                    <div className="timer-card__actions">
                      {timer.state === "idle" || timer.state === "cancelled" ? (
                        <Button
                          variant="primary"
                          icon="play"
                          disabled={busy}
                          onClick={() =>
                            void run(timer.id, () => startTimer(timer.id), {
                              clearsAlert: true,
                            })
                          }
                        >
                          Iniciar
                        </Button>
                      ) : null}
                      {timer.state === "running" ? (
                        <>
                          <Button
                            variant="secondary"
                            icon="pause"
                            disabled={busy}
                            onClick={() => void run(timer.id, () => pauseTimer(timer.id))}
                          >
                            Pausar
                          </Button>
                          <Button
                            variant="ghost"
                            icon="stop"
                            disabled={busy}
                            onClick={() =>
                              void run(timer.id, () => cancelTimer(timer.id), {
                                clearsAlert: true,
                              })
                            }
                          >
                            Cancelar
                          </Button>
                        </>
                      ) : null}
                      {timer.state === "paused" ? (
                        <>
                          <Button
                            variant="primary"
                            icon="play"
                            disabled={busy}
                            onClick={() => void run(timer.id, () => resumeTimer(timer.id))}
                          >
                            Retomar
                          </Button>
                          <Button
                            variant="ghost"
                            icon="refresh"
                            disabled={busy}
                            onClick={() =>
                              void run(timer.id, () => restartTimer(timer.id), {
                                clearsAlert: true,
                              })
                            }
                          >
                            Reiniciar
                          </Button>
                          <Button
                            variant="ghost"
                            icon="stop"
                            disabled={busy}
                            onClick={() =>
                              void run(timer.id, () => cancelTimer(timer.id), {
                                clearsAlert: true,
                              })
                            }
                          >
                            Cancelar
                          </Button>
                        </>
                      ) : null}
                      {timer.state === "completed" ? (
                        <>
                          <Button
                            variant="primary"
                            icon="stop"
                            disabled={busy}
                            onClick={() =>
                              void run(timer.id, () => stopTimerAlert(timer.id), {
                                clearsAlert: true,
                              })
                            }
                          >
                            Parar alerta
                          </Button>
                          <Button
                            variant="ghost"
                            icon="refresh"
                            disabled={busy}
                            onClick={() =>
                              void run(timer.id, () => restartTimer(timer.id), {
                                clearsAlert: true,
                              })
                            }
                          >
                            Reiniciar
                          </Button>
                        </>
                      ) : null}
                      <IconButton
                        label="Excluir timer"
                        icon="trash"
                        variant="danger"
                        disabled={busy}
                        onClick={() =>
                          void run(timer.id, () => deleteTimer(timer.id), {
                            clearsAlert: true,
                          })
                        }
                      />
                    </div>
                  </div>
                  <div
                    className="progress"
                    role="progressbar"
                    aria-label="Progresso do timer"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={Math.round(progress * 100)}
                  >
                    <span style={{ width: `${progress * 100}%` }} />
                  </div>
                </li>
              );
            })}
        </ul>
      )}
    </div>
  );
}
