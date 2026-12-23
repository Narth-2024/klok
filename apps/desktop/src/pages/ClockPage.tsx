import { ClockFace } from "../components/ClockFace";
import { Badge, Button, Icon } from "../components/Ui";
import type { AlarmDto, PlatformStatusDto, SettingsMap } from "../lib/api";
import { settingsBool } from "../lib/api";
import { formatClockLabel, formatOccurrenceDate, recurrenceLabel, timeUntil } from "../lib/format";
import type { PageId } from "../lib/navigation";
import { formatUtcOffset } from "../lib/time";

interface ClockPageProps {
  now: Date;
  timezoneId: string;
  offsetSeconds: number;
  settings: SettingsMap;
  alarms: AlarmDto[];
  platformStatus: PlatformStatusDto | null;
  onNavigate: (page: PageId) => void;
  onNewAlarm: () => void;
}

export function ClockPage({
  now,
  timezoneId,
  offsetSeconds,
  settings,
  alarms,
  platformStatus,
  onNavigate,
  onNewAlarm,
}: ClockPageProps) {
  const showSeconds = settingsBool(settings, "clock.showSeconds", true);
  const showDate = settingsBool(settings, "clock.showDate", true);
  const use24Hour = settingsBool(settings, "clock.use24Hour", true);

  const upcoming = alarms
    .filter((alarm) => alarm.enabled && alarm.nextOccurrence)
    .sort((a, b) => {
      const aTime = a.nextOccurrence ? Date.parse(a.nextOccurrence.triggerAtUtc) : Infinity;
      const bTime = b.nextOccurrence ? Date.parse(b.nextOccurrence.triggerAtUtc) : Infinity;
      return aTime - bTime;
    });
  const nextAlarm = upcoming[0] ?? null;
  const enabledCount = alarms.filter((alarm) => alarm.enabled).length;

  const schedulerNative = platformStatus?.scheduler.native ?? false;
  const schedulerLabel = platformStatus
    ? schedulerNative
      ? platformStatus.scheduler.backend === "linux_systemd_user"
        ? "Scheduler nativo (systemd --user)"
        : "Scheduler nativo (Task Scheduler)"
      : "Fallback em processo"
    : "Verificando agendador…";

  return (
    <div className="page page--clock">
      <div className="clock-hero">
        <div className="clock-hero__face">
          <ClockFace
            now={now}
            timezoneId={timezoneId}
            offsetSeconds={offsetSeconds}
            showSeconds={showSeconds}
            showDate={showDate}
            use24Hour={use24Hour}
          />
        </div>

        <aside className="clock-hero__side" aria-label="Próximo alarme">
          <div className="panel next-alarm">
            <div className="panel__top">
              <span className="eyebrow">Próximo alarme</span>
              <Icon name="alarm" size={18} />
            </div>
            {nextAlarm && nextAlarm.nextOccurrence ? (
              <>
                <p className="next-alarm__time">{formatClockLabel(nextAlarm.localTime)}</p>
                <p className="next-alarm__title">{nextAlarm.title || "Alarme"}</p>
                <p className="next-alarm__meta">
                  {formatOccurrenceDate(nextAlarm.nextOccurrence.triggerAtUtc)} ·{" "}
                  {timeUntil(nextAlarm.nextOccurrence.triggerAtUtc, now)}
                </p>
                <p className="next-alarm__recurrence">{recurrenceLabel(nextAlarm.recurrence)}</p>
              </>
            ) : (
              <>
                <p className="next-alarm__empty-title">Nenhum alarme ativo</p>
                <p className="next-alarm__meta">
                  Crie um alarme único ou recorrente para começar.
                </p>
              </>
            )}
            <div className="next-alarm__actions">
              <Button variant="primary" icon="plus" onClick={onNewAlarm}>
                Novo alarme
              </Button>
              <Button variant="ghost" onClick={() => onNavigate("alarms")}>
                Ver todos
              </Button>
            </div>
          </div>

          <div className="panel reliability-card" aria-label="Confiabilidade dos alarmes">
            <div className="panel__top">
              <span className="eyebrow">Confiabilidade</span>
              <Badge tone={schedulerNative ? "good" : "warn"}>
                {schedulerNative ? "Nativo" : "Fallback"}
              </Badge>
            </div>
            <p className="reliability-card__title">{schedulerLabel}</p>
            <p className="reliability-card__detail">
              {platformStatus
                ? platformStatus.scheduler.detail
                : "Consultando o backend de agendamento do sistema."}
            </p>
            <p className="reliability-card__foot">
              {platformStatus?.scheduler.survivesProcessExit
                ? "Os alarmes continuam agendados com o Klok fechado."
                : "Mantenha o Klok aberto para receber alarmes."}
              {platformStatus && !platformStatus.scheduler.wakeFromSuspend
                ? " Acordar o computador da suspensão não é garantido."
                : ""}
            </p>
            <Button variant="ghost" onClick={() => onNavigate("settings")}>
              Ver status da plataforma
            </Button>
          </div>
        </aside>
      </div>

      <div className="quick-grid">
        <button type="button" className="quick-card" onClick={() => onNavigate("alarms")}>
          <span className="quick-card__icon">
            <Icon name="alarm" />
          </span>
          <span className="quick-card__label">Alarmes</span>
          <strong>{enabledCount} ativo{enabledCount === 1 ? "" : "s"}</strong>
          <span className="quick-card__meta">{alarms.length} no total</span>
        </button>
        <button type="button" className="quick-card" onClick={() => onNavigate("timer")}>
          <span className="quick-card__icon">
            <Icon name="timer" />
          </span>
          <span className="quick-card__label">Timer</span>
          <strong>Contagem regressiva</strong>
          <span className="quick-card__meta">Presets rápidos e múltiplos timers</span>
        </button>
        <button type="button" className="quick-card" onClick={() => onNavigate("stopwatch")}>
          <span className="quick-card__icon">
            <Icon name="stopwatch" />
          </span>
          <span className="quick-card__label">Cronômetro</span>
          <strong>Voltas e parciais</strong>
          <span className="quick-card__meta">Precisão monotônica</span>
        </button>
        <button type="button" className="quick-card" onClick={() => onNavigate("library")}>
          <span className="quick-card__icon">
            <Icon name="music" />
          </span>
          <span className="quick-card__label">Biblioteca</span>
          <strong>Áudio local</strong>
          <span className="quick-card__meta">WAV, MP3, FLAC e OGG</span>
        </button>
      </div>

      <footer className="clock-footer">
        <span>
          {timezoneId} · {formatUtcOffset(offsetSeconds)}
        </span>
        <span>Dados 100% locais · sem conta · sem nuvem</span>
      </footer>
    </div>
  );
}
