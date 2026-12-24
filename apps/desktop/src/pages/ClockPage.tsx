import { ClockFace } from "../components/ClockFace";
import { Button, Icon } from "../components/Ui";
import type { AlarmDto, SettingsMap } from "../lib/api";
import { settingsBool } from "../lib/api";
import { formatClockLabel, formatOccurrenceDate, recurrenceLabel, timeUntil } from "../lib/format";
import type { PageId } from "../lib/navigation";

interface ClockPageProps {
  now: Date;
  timezoneId: string;
  offsetSeconds: number;
  settings: SettingsMap;
  alarms: AlarmDto[];
  onNavigate: (page: PageId) => void;
  onNewAlarm: () => void;
}

export function ClockPage({
  now,
  timezoneId,
  offsetSeconds,
  settings,
  alarms,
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
            <div className="next-alarm__head">
              <span className="panel-label">Próximo alarme</span>
              <Icon name="alarm" size={16} />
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
                <p className="next-alarm__meta">Crie um alarme único ou recorrente.</p>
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
        </aside>
      </div>

      <nav className="quick-grid" aria-label="Atalhos">
        <button type="button" className="quick-card" onClick={() => onNavigate("alarms")}>
          <Icon name="alarm" size={17} />
          <span className="quick-card__text">
            <strong>Alarmes</strong>
            <span>
              {enabledCount} ativo{enabledCount === 1 ? "" : "s"} de {alarms.length}
            </span>
          </span>
        </button>
        <button type="button" className="quick-card" onClick={() => onNavigate("timer")}>
          <Icon name="timer" size={17} />
          <span className="quick-card__text">
            <strong>Timer</strong>
            <span>Contagem regressiva</span>
          </span>
        </button>
        <button type="button" className="quick-card" onClick={() => onNavigate("stopwatch")}>
          <Icon name="stopwatch" size={17} />
          <span className="quick-card__text">
            <strong>Cronômetro</strong>
            <span>Voltas e parciais</span>
          </span>
        </button>
        <button type="button" className="quick-card" onClick={() => onNavigate("library")}>
          <Icon name="music" size={17} />
          <span className="quick-card__text">
            <strong>Biblioteca</strong>
            <span>Áudio local</span>
          </span>
        </button>
      </nav>
    </div>
  );
}
