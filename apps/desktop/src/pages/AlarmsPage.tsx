import { useEffect, useMemo, useState, type FormEvent } from "react";

import {
  Badge,
  Button,
  EmptyState,
  ErrorBanner,
  Field,
  IconButton,
  LoadingState,
  Modal,
  SectionHeader,
  Toggle,
} from "../components/Ui";
import {
  deleteAlarm,
  errorMessage,
  saveAlarm,
  setAlarmEnabled,
  stopTestAlarmSound,
  testAlarmSound,
  type AlarmDto,
  type AlarmInput,
  type MediaDto,
  type RecurrenceDto,
} from "../lib/api";
import {
  WEEKDAYS,
  formatClockLabel,
  formatOccurrenceDate,
  recurrenceLabel,
  timeUntil,
} from "../lib/format";

interface AlarmsPageProps {
  alarms: AlarmDto[];
  media: MediaDto[];
  loading: boolean;
  error: string | null;
  now: Date;
  timezoneId: string;
  createRequested: number;
  onReload: () => Promise<void>;
  onChanged: () => void;
}

function localDateString(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function defaultTimeValue(alarm: AlarmDto | null): string {
  if (!alarm) return "07:00";
  const parts = alarm.localTime.split(":");
  return `${parts[0]?.padStart(2, "0") ?? "07"}:${parts[1]?.padStart(2, "0") ?? "00"}`;
}

function AlarmEditor({
  alarm,
  media,
  timezoneId,
  onClose,
  onSaved,
}: {
  alarm: AlarmDto | null;
  media: MediaDto[];
  timezoneId: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [title, setTitle] = useState(alarm?.title ?? "");
  const [time, setTime] = useState(defaultTimeValue(alarm));
  const [recurrenceType, setRecurrenceType] = useState<"once" | "weekly">(
    alarm?.recurrence.type ?? "weekly",
  );
  const [onceDate, setOnceDate] = useState(() => {
    if (alarm?.recurrence.type === "once") return alarm.recurrence.date;
    const tomorrow = new Date();
    tomorrow.setDate(tomorrow.getDate() + 1);
    return localDateString(tomorrow);
  });
  const [days, setDays] = useState<number[]>(
    alarm?.recurrence.type === "weekly" ? alarm.recurrence.days : [1, 2, 3, 4, 5],
  );
  const [soundId, setSoundId] = useState(alarm?.soundId ?? "");
  const [volumePercent, setVolumePercent] = useState(Math.round((alarm?.volume ?? 0.75) * 100));
  const [fadeInMs, setFadeInMs] = useState(alarm?.fadeInMs ?? 0);
  const [snoozeMinutes, setSnoozeMinutes] = useState(alarm?.snoozeMinutes ?? 9);
  const [enabled, setEnabled] = useState(alarm?.enabled ?? true);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const availableMedia = useMemo(
    () => media.filter((item) => item.availability === "available"),
    [media],
  );
  const missingSelectedSound =
    soundId && !availableMedia.some((item) => item.id === soundId);

  const toggleDay = (iso: number) => {
    setDays((current) =>
      current.includes(iso) ? current.filter((day) => day !== iso) : [...current, iso].sort(),
    );
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setError(null);
    if (!/^\d{2}:\d{2}(:\d{2})?$/.test(time)) {
      setError("Informe um horário válido no formato HH:MM.");
      return;
    }
    if (recurrenceType === "weekly" && days.length === 0) {
      setError("Escolha ao menos um dia da semana para a repetição.");
      return;
    }
    if (recurrenceType === "once" && !onceDate) {
      setError("Escolha a data do alarme único.");
      return;
    }
    if (!Number.isFinite(snoozeMinutes) || snoozeMinutes < 0 || snoozeMinutes > 240) {
      setError("A soneca deve estar entre 0 e 240 minutos.");
      return;
    }
    const recurrence: RecurrenceDto =
      recurrenceType === "once"
        ? { type: "once", date: onceDate }
        : { type: "weekly", days: [...days].sort((a, b) => a - b) };

    const input: AlarmInput = {
      id: alarm?.id ?? null,
      title: title.trim(),
      enabled,
      localTime: time,
      timezoneId: alarm?.timezoneId || timezoneId || "UTC",
      recurrence,
      soundId: soundId || null,
      volume: Math.min(1, Math.max(0, volumePercent / 100)),
      fadeInMs: Math.max(0, Math.min(60_000, Number(fadeInMs) || 0)),
      snoozeMinutes: Math.max(0, Math.round(Number(snoozeMinutes) || 0)),
    };

    setSaving(true);
    try {
      await saveAlarm(input);
      onSaved();
      onClose();
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      title={alarm ? "Editar alarme" : "Novo alarme"}
      subtitle="Horário civil no fuso local; o Klok cuida de DST e mudanças de relógio."
      onClose={onClose}
      size="lg"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button variant="primary" icon="check" type="submit" form="alarm-form" disabled={saving}>
            {saving ? "Salvando…" : "Salvar alarme"}
          </Button>
        </>
      }
    >
      <form id="alarm-form" className="form-stack" onSubmit={submit} noValidate>
        {error ? <div className="inline-error" role="alert">{error}</div> : null}

        <div className="form-grid form-grid--2">
          <Field label="Título (opcional)" htmlFor="alarm-title">
            <input
              id="alarm-title"
              className="input"
              type="text"
              value={title}
              maxLength={80}
              placeholder="Acordar, reunião, remédio…"
              onChange={(event) => setTitle(event.target.value)}
            />
          </Field>
          <Field label="Horário" htmlFor="alarm-time">
            <input
              id="alarm-time"
              className="input input--time"
              type="time"
              value={time}
              required
              onChange={(event) => setTime(event.target.value)}
            />
          </Field>
        </div>

        <fieldset className="fieldset">
          <legend>Recorrência</legend>
          <div className="segmented" role="group" aria-label="Tipo de recorrência">
            <button
              type="button"
              className={recurrenceType === "weekly" ? "is-active" : ""}
              aria-pressed={recurrenceType === "weekly"}
              onClick={() => setRecurrenceType("weekly")}
            >
              Repetir nos dias
            </button>
            <button
              type="button"
              className={recurrenceType === "once" ? "is-active" : ""}
              aria-pressed={recurrenceType === "once"}
              onClick={() => setRecurrenceType("once")}
            >
              Uma vez
            </button>
          </div>

          {recurrenceType === "weekly" ? (
            <div className="weekday-picker" role="group" aria-label="Dias da semana">
              {WEEKDAYS.map((weekday) => {
                const active = days.includes(weekday.iso);
                return (
                  <button
                    key={weekday.iso}
                    type="button"
                    className={`weekday ${active ? "is-active" : ""}`}
                    aria-pressed={active}
                    aria-label={weekday.long}
                    onClick={() => toggleDay(weekday.iso)}
                  >
                    {weekday.short}
                  </button>
                );
              })}
            </div>
          ) : (
            <Field label="Data" htmlFor="alarm-date" hint="Alarmes únicos passados não são reagendados.">
              <input
                id="alarm-date"
                className="input"
                type="date"
                value={onceDate}
                min={localDateString(new Date())}
                onChange={(event) => setOnceDate(event.target.value)}
              />
            </Field>
          )}
        </fieldset>

        <div className="form-grid form-grid--2">
          <Field
            label="Som do alarme"
            htmlFor="alarm-sound"
            hint="Sem som selecionado, ou com arquivo ausente, o Klok usa o som de emergência embutido."
          >
            <select
              id="alarm-sound"
              className="input"
              value={soundId}
              onChange={(event) => setSoundId(event.target.value)}
            >
              <option value="">Som de emergência (embutido)</option>
              {availableMedia.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.title || item.path.split(/[\\/]/).pop() || "Faixa"}
                  {item.artist ? ` — ${item.artist}` : ""}
                </option>
              ))}
              {missingSelectedSound ? (
                <option value={soundId}>Arquivo removido da biblioteca</option>
              ) : null}
            </select>
          </Field>
          <Field label={`Volume do alarme · ${volumePercent}%`} htmlFor="alarm-volume">
            <input
              id="alarm-volume"
              className="range"
              type="range"
              min={0}
              max={100}
              step={1}
              value={volumePercent}
              onChange={(event) => setVolumePercent(Number(event.target.value))}
            />
          </Field>
        </div>

        <div className="form-grid form-grid--3">
          <Field label="Fade-in" htmlFor="alarm-fade">
            <select
              id="alarm-fade"
              className="input"
              value={fadeInMs}
              onChange={(event) => setFadeInMs(Number(event.target.value))}
            >
              <option value={0}>Sem fade-in</option>
              <option value={1000}>1 segundo</option>
              <option value={3000}>3 segundos</option>
              <option value={5000}>5 segundos</option>
              <option value={10000}>10 segundos</option>
              <option value={30000}>30 segundos</option>
            </select>
          </Field>
          <Field label="Soneca (minutos)" htmlFor="alarm-snooze">
            <input
              id="alarm-snooze"
              className="input"
              type="number"
              min={0}
              max={240}
              value={snoozeMinutes}
              onChange={(event) => setSnoozeMinutes(Number(event.target.value))}
            />
          </Field>
          <div className="field field--toggle">
            <span className="field__label">Estado</span>
            <Toggle
              label="Ativo"
              checked={enabled}
              onChange={setEnabled}
            />
          </div>
        </div>
      </form>
    </Modal>
  );
}

export function AlarmsPage({
  alarms,
  media,
  loading,
  error,
  now,
  timezoneId,
  createRequested,
  onReload,
  onChanged,
}: AlarmsPageProps) {
  const [editorOpen, setEditorOpen] = useState(false);
  const [handledCreate, setHandledCreate] = useState(0);
  const [editing, setEditing] = useState<AlarmDto | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [testingId, setTestingId] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<AlarmDto | null>(null);

  useEffect(() => {
    return () => {
      if (testingId) void stopTestAlarmSound(testingId).catch(() => undefined);
    };
  }, [testingId]);

  if (createRequested > handledCreate) {
    setHandledCreate(createRequested);
    setEditing(null);
    setEditorOpen(true);
  }

  const openCreate = () => {
    setEditing(null);
    setEditorOpen(true);
  };

  const openEdit = (alarm: AlarmDto) => {
    setEditing(alarm);
    setEditorOpen(true);
  };

  const toggleEnabled = async (alarm: AlarmDto, enabled: boolean) => {
    setActionError(null);
    setBusyId(alarm.id);
    try {
      await setAlarmEnabled(alarm.id, enabled);
      onChanged();
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBusyId(null);
    }
  };

  const remove = (alarm: AlarmDto) => {
    setActionError(null);
    setDeleteTarget(alarm);
  };

  const confirmRemove = async () => {
    if (!deleteTarget) return;
    const alarm = deleteTarget;
    setActionError(null);
    setBusyId(alarm.id);
    try {
      await deleteAlarm(alarm.id);
      setDeleteTarget(null);
      onChanged();
    } catch (caught) {
      setDeleteTarget(null);
      setActionError(errorMessage(caught));
    } finally {
      setBusyId(null);
    }
  };

  const toggleTest = async (alarm: AlarmDto) => {
    setActionError(null);
    try {
      if (testingId === alarm.id) {
        await stopTestAlarmSound(alarm.id);
        setTestingId(null);
      } else {
        if (testingId) await stopTestAlarmSound(testingId);
        await testAlarmSound(alarm.id);
        setTestingId(alarm.id);
      }
    } catch (caught) {
      setActionError(errorMessage(caught));
      setTestingId(null);
    }
  };

  const sorted = useMemo(
    () =>
      [...alarms].sort((a, b) =>
        a.localTime.localeCompare(b.localTime) || a.title.localeCompare(b.title),
      ),
    [alarms],
  );

  const deleting = deleteTarget ? busyId === deleteTarget.id : false;
  const deleteLabel = deleteTarget
    ? deleteTarget.title || formatClockLabel(deleteTarget.localTime)
    : "";

  return (
    <div className="page">
      <SectionHeader
        eyebrow="Alarmes"
        title="Horários que respeitam sua rotina"
        description="Alarmes únicos ou semanais, com soneca configurável, volume próprio e som local."
        actions={
          <Button variant="primary" icon="plus" onClick={openCreate}>
            Novo alarme
          </Button>
        }
      />

      {error ? <ErrorBanner message={error} onRetry={() => void onReload()} /> : null}
      {actionError ? (
        <div className="inline-error" role="alert">
          {actionError}
        </div>
      ) : null}

      {loading && alarms.length === 0 ? (
        <LoadingState label="Carregando alarmes…" />
      ) : sorted.length === 0 ? (
        <EmptyState
          icon="alarm"
          title="Nenhum alarme ainda"
          description="Crie seu primeiro alarme para acordar, lembrar de uma pausa ou organizar o dia."
          action={
            <Button variant="primary" icon="plus" onClick={openCreate}>
              Criar alarme
            </Button>
          }
        />
      ) : (
        <ul className="alarm-list" aria-label="Lista de alarmes">
          {sorted.map((alarm) => {
            const next = alarm.nextOccurrence;
            const busy = busyId === alarm.id;
            return (
              <li key={alarm.id} className={`alarm-card ${alarm.enabled ? "" : "alarm-card--off"}`}>
                <div className="alarm-card__main">
                  <p className="alarm-card__time">{formatClockLabel(alarm.localTime)}</p>
                  <div className="alarm-card__info">
                    <h2>{alarm.title || "Alarme"}</h2>
                    <p className="alarm-card__meta">
                      {recurrenceLabel(alarm.recurrence)}
                      <span aria-hidden="true"> · </span>
                      Soneca {alarm.snoozeMinutes} min
                    </p>
                    <p className="alarm-card__next">
                      {alarm.enabled ? (
                        next ? (
                          <>
                            Próximo: {formatOccurrenceDate(next.triggerAtUtc)}{" "}
                            <span className="muted">({timeUntil(next.triggerAtUtc, now)})</span>
                          </>
                        ) : (
                          "Sem próxima ocorrência futura"
                        )
                      ) : (
                        "Desativado"
                      )}
                    </p>
                  </div>
                </div>

                <div className="alarm-card__controls">
                  <Badge tone={alarm.enabled ? "good" : "neutral"}>
                    {alarm.enabled ? "Ativo" : "Inativo"}
                  </Badge>
                  <Toggle
                    label={`Ativar alarme ${alarm.title || formatClockLabel(alarm.localTime)}`}
                    checked={alarm.enabled}
                    disabled={busy}
                    hideLabel
                    onChange={(nextValue) => void toggleEnabled(alarm, nextValue)}
                  />
                  <div className="alarm-card__buttons">
                    <IconButton
                      label={testingId === alarm.id ? "Parar teste de som" : "Testar som"}
                      icon={testingId === alarm.id ? "stop" : "play"}
                      onClick={() => void toggleTest(alarm)}
                    />
                    <IconButton label="Editar alarme" icon="edit" onClick={() => openEdit(alarm)} />
                    <IconButton
                      label="Excluir alarme"
                      icon="trash"
                      variant="danger"
                      disabled={busy}
                      onClick={() => void remove(alarm)}
                    />
                  </div>
                </div>
              </li>
            );
          })}
        </ul>
      )}

      {editorOpen ? (
        <AlarmEditor
          alarm={editing}
          media={media}
          timezoneId={timezoneId}
          onClose={() => setEditorOpen(false)}
          onSaved={onChanged}
        />
      ) : null}

      {deleteTarget ? (
        <Modal
          title="Excluir alarme"
          subtitle="Esta ação não pode ser desfeita."
          role="alertdialog"
          size="sm"
          onClose={() => {
            if (!deleting) setDeleteTarget(null);
          }}
          footer={
            <>
              <Button
                variant="ghost"
                disabled={deleting}
                onClick={() => setDeleteTarget(null)}
              >
                Cancelar
              </Button>
              <Button
                variant="danger"
                icon="trash"
                disabled={deleting}
                onClick={() => void confirmRemove()}
              >
                {deleting ? "Excluindo…" : "Excluir alarme"}
              </Button>
            </>
          }
        >
          <p>
            Excluir o alarme <strong>“{deleteLabel}”</strong>? O horário e a recorrência
            serão removidos do Klok.
          </p>
        </Modal>
      ) : null}
    </div>
  );
}
