import { useState } from "react";

import { Button, Icon } from "./Ui";
import type { ActiveAlarmDto, AudioStateDto } from "../lib/api";
import { formatClockLabel, formatOccurrenceDate, timeUntil } from "../lib/format";

interface AlarmOverlayProps {
  alarms: ActiveAlarmDto[];
  audio: AudioStateDto | null;
  now: Date;
  busy: boolean;
  error: string | null;
  onDismiss: (occurrenceId: string) => void;
  onSnooze: (occurrenceId: string, minutes?: number) => void;
  onVolume: (occurrenceId: string, volume: number) => void;
}

export function AlarmOverlay({
  alarms,
  audio,
  now,
  busy,
  error,
  onDismiss,
  onSnooze,
  onVolume,
}: AlarmOverlayProps) {
  const current = alarms[0];
  if (!current) return null;
  return (
    <AlarmOverlayCard
      key={current.occurrence.id}
      current={current}
      audio={audio}
      now={now}
      busy={busy}
      error={error}
      queuedCount={alarms.length - 1}
      onDismiss={onDismiss}
      onSnooze={onSnooze}
      onVolume={onVolume}
    />
  );
}

function AlarmOverlayCard({
  current,
  audio,
  now,
  busy,
  error,
  queuedCount,
  onDismiss,
  onSnooze,
  onVolume,
}: {
  current: ActiveAlarmDto;
  audio: AudioStateDto | null;
  now: Date;
  busy: boolean;
  error: string | null;
  queuedCount: number;
  onDismiss: (occurrenceId: string) => void;
  onSnooze: (occurrenceId: string, minutes?: number) => void;
  onVolume: (occurrenceId: string, volume: number) => void;
}) {
  const [volumePercent, setVolumePercent] = useState(Math.round(current.volume * 100));
  const occurrenceId = current.occurrence.id;
  const audioActive =
    audio?.activeAlarm && audio.activeAlarm.occurrenceId === occurrenceId
      ? audio.activeAlarm
      : audio?.activeAlarm ?? null;
  const usingFallback = audioActive?.usingFallback ?? false;
  const fallbackReason = audioActive?.fallbackReason;

  return (
    <div className="alarm-overlay" role="alertdialog" aria-modal="true" aria-label="Alarme tocando">
      <div className="alarm-overlay__glow" aria-hidden="true" />
      <div className="alarm-overlay__card">
        <div className="alarm-overlay__badge">
          <span className="pulse-dot" aria-hidden="true" />
          Alarme tocando
        </div>
        <p className="alarm-overlay__time" data-testid="ringing-time">
          {formatClockLabel(current.alarm.localTime)}
        </p>
        <h1 className="alarm-overlay__title">{current.alarm.title || "Alarme"}</h1>
        <p className="alarm-overlay__meta">
          Disparado em {formatOccurrenceDate(current.occurrence.triggerAtUtc)} ·{" "}
          {timeUntil(current.occurrence.triggerAtUtc, now)}
        </p>

        {usingFallback ? (
          <div className="notice notice--warn" role="status">
            <Icon name="bell" size={18} />
            <div>
              <strong>
                {fallbackReason === "invalid_source"
                  ? "Não foi possível decodificar o som original."
                  : "Som original indisponível."}
              </strong>
              <p>O Klok está usando o som de emergência embutido.</p>
            </div>
          </div>
        ) : null}

        {queuedCount > 0 ? (
          <p className="alarm-overlay__queue">
            Mais {queuedCount} alarme{queuedCount === 1 ? "" : "s"} na fila após este.
          </p>
        ) : null}

        {error ? (
          <div className="inline-error" role="alert">
            {error}
          </div>
        ) : null}

        <div className="alarm-overlay__volume">
          <label htmlFor="ringing-volume">
            <Icon name="speaker" size={16} /> Volume {volumePercent}%
          </label>
          <input
            id="ringing-volume"
            className="range"
            type="range"
            min={0}
            max={100}
            step={1}
            value={volumePercent}
            disabled={busy}
            onChange={(event) => {
              const next = Number(event.target.value);
              setVolumePercent(next);
              onVolume(occurrenceId, next / 100);
            }}
          />
        </div>

        <div className="alarm-overlay__actions">
          <Button
            variant="primary"
            icon="bell"
            disabled={busy}
            onClick={() => onSnooze(occurrenceId, current.snoozeMinutes)}
          >
            Soneca {current.snoozeMinutes} min
          </Button>
          <Button
            variant="secondary"
            icon="stop"
            disabled={busy}
            onClick={() => onDismiss(occurrenceId)}
          >
            Desligar
          </Button>
        </div>
      </div>
    </div>
  );
}
