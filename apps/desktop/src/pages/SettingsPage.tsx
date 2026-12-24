import { useState } from "react";

import {
  Badge,
  Button,
  ErrorBanner,
  Icon,
  LoadingState,
  SectionHeader,
  Toggle,
} from "../components/Ui";
import {
  errorMessage,
  exportBackup,
  importBackup,
  pickBackupFile,
  pickBackupSavePath,
  previewBackup,
  reconcileScheduler,
  setAutostart,
  setSetting,
  settingsBool,
  settingsNumber,
  type AudioDeviceDto,
  type BackupSummaryDto,
  type PlatformStatusDto,
  type SchedulerReportDto,
  type SettingsMap,
} from "../lib/api";
import { formatClockTime } from "../lib/time";

interface SettingsPageProps {
  settings: SettingsMap;
  platformStatus: PlatformStatusDto | null;
  devices: AudioDeviceDto[];
  loading: boolean;
  error: string | null;
  now: Date;
  timezoneId: string;
  offsetSeconds: number;
  onReload: () => Promise<void>;
  onSettingsChanged: (settings: SettingsMap) => void;
  onPlatformChanged: (status: PlatformStatusDto) => void;
  onReloadDevices: () => Promise<void>;
  onImported: () => Promise<void>;
}

export function SettingsPage({
  settings,
  platformStatus,
  devices,
  loading,
  error,
  now,
  timezoneId,
  offsetSeconds,
  onReload,
  onSettingsChanged,
  onPlatformChanged,
  onReloadDevices,
  onImported,
}: SettingsPageProps) {
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [reconciling, setReconciling] = useState(false);
  const [report, setReport] = useState<SchedulerReportDto | null>(null);
  const [backupBusy, setBackupBusy] = useState(false);
  const [importPath, setImportPath] = useState<string | null>(null);
  const [importPreview, setImportPreview] = useState<BackupSummaryDto | null>(null);

  const showSeconds = settingsBool(settings, "clock.showSeconds", true);
  const showDate = settingsBool(settings, "clock.showDate", true);
  const use24Hour = settingsBool(settings, "clock.use24Hour", true);
  const masterVolume = settingsNumber(settings, "audio.masterVolume", 1);
  const previewVolume = settingsNumber(settings, "audio.previewVolume", 0.7);
  const closeToTray = settingsBool(settings, "behavior.closeToTray", false);
  const notifications = settingsBool(settings, "behavior.notifications", true);
  const maxActive = Math.round(settingsNumber(settings, "timer.maxActive", 5));

  const saveSetting = async (key: string, value: unknown) => {
    setActionError(null);
    setNotice(null);
    setBusyKey(key);
    try {
      const updated = await setSetting(key, value);
      onSettingsChanged(updated);
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBusyKey(null);
    }
  };

  const toggleAutostart = async (enabled: boolean) => {
    setActionError(null);
    setNotice(null);
    setBusyKey("autostart");
    try {
      const status = await setAutostart(enabled);
      onPlatformChanged(status);
      setNotice(
        enabled
          ? "Inicialização automática ativada para o usuário atual."
          : "Inicialização automática desativada.",
      );
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBusyKey(null);
    }
  };

  const runReconcile = async () => {
    setActionError(null);
    setNotice(null);
    setReconciling(true);
    try {
      const result = await reconcileScheduler();
      setReport(result);
      setNotice(
        `Reconciliação concluída: ${result.scheduled} agendado(s), ${result.cancelled} cancelado(s), ${result.due} vencido(s).`,
      );
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setReconciling(false);
    }
  };

  const handleExportBackup = async () => {
    setActionError(null);
    setNotice(null);
    const path = await pickBackupSavePath();
    if (!path) return;
    setBackupBusy(true);
    try {
      const result = await exportBackup(path);
      setNotice(
        `Backup exportado em ${result.path}: ${result.summary.alarms} alarme(s), ${result.summary.media} mídia(s), ${result.summary.playlists} playlist(s) e ${result.summary.settings} ajuste(s).`,
      );
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBackupBusy(false);
    }
  };

  const handleSelectImport = async () => {
    setActionError(null);
    setNotice(null);
    const path = await pickBackupFile();
    if (!path) return;
    setBackupBusy(true);
    try {
      const summary = await previewBackup(path);
      setImportPath(path);
      setImportPreview(summary);
    } catch (caught) {
      setImportPath(null);
      setImportPreview(null);
      setActionError(errorMessage(caught));
    } finally {
      setBackupBusy(false);
    }
  };

  const cancelImport = () => {
    setImportPath(null);
    setImportPreview(null);
  };

  const confirmImport = async () => {
    if (!importPath) return;
    setActionError(null);
    setNotice(null);
    setBackupBusy(true);
    try {
      const result = await importBackup(importPath);
      setImportPath(null);
      setImportPreview(null);
      await onImported();
      const failures = result.scheduler.failures;
      setNotice(
        failures.length > 0
          ? `Backup importado (${result.summary.alarms} alarme(s), ${result.summary.media} mídia(s), ${result.summary.playlists} playlist(s)), mas a reconciliação reportou ${failures.length} falha(s): ${failures.join("; ")}`
          : `Backup importado: ${result.summary.alarms} alarme(s), ${result.summary.media} mídia(s), ${result.summary.playlists} playlist(s) e ${result.summary.settings} ajuste(s); ${result.scheduler.scheduled} alarme(s) reagendado(s).`,
      );
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBackupBusy(false);
    }
  };

  if (loading && !platformStatus) {
    return (
      <div className="page">
        <SectionHeader
          eyebrow="Ajustes"
          title="Preferências e plataforma"
          description="Relógio, áudio, comportamento do aplicativo e status do agendador do sistema."
        />
        <LoadingState label="Carregando ajustes…" />
      </div>
    );
  }

  return (
    <div className="page">
      <SectionHeader
        eyebrow="Ajustes"
        title="Preferências e plataforma"
        description="Relógio, áudio, comportamento do aplicativo e status do agendador do sistema."
        actions={
          <Button variant="ghost" icon="refresh" onClick={() => void onReload()}>
            Recarregar
          </Button>
        }
      />

      {error ? <ErrorBanner message={error} onRetry={() => void onReload()} /> : null}
      {actionError ? (
        <div className="inline-error" role="alert">
          {actionError}
        </div>
      ) : null}
      {notice ? (
        <div className="notice notice--info" role="status">
          <Icon name="check" size={18} />
          <p>{notice}</p>
        </div>
      ) : null}

      <div className="settings-grid">
        <section className="panel settings-panel" aria-label="Relógio e exibição">
          <header className="panel__top">
            <div>
              <span className="eyebrow">Relógio e exibição</span>
              <h2>Como a hora aparece</h2>
            </div>
            <Icon name="clock" />
          </header>

          <div className="clock-preview" aria-label="Prévia do relógio">
            <p className="clock-preview__time">
              {formatClockTime(now, showSeconds, use24Hour)}
            </p>
            <p className="clock-preview__meta">
              {timezoneId} · {offsetSeconds >= 0 ? "+" : "-"}
              {String(Math.floor(Math.abs(offsetSeconds) / 3600)).padStart(2, "0")}:
              {String(Math.floor((Math.abs(offsetSeconds) % 3600) / 60)).padStart(2, "0")}
            </p>
          </div>

          <div className="settings-list">
            <Toggle
              label="Exibir segundos"
              description="Mostra os segundos no relógio principal."
              checked={showSeconds}
              disabled={busyKey === "clock.showSeconds"}
              onChange={(next) => void saveSetting("clock.showSeconds", next)}
            />
            <Toggle
              label="Exibir data"
              description="Mostra dia da semana, dia, mês e ano abaixo da hora."
              checked={showDate}
              disabled={busyKey === "clock.showDate"}
              onChange={(next) => void saveSetting("clock.showDate", next)}
            />
            <Toggle
              label="Formato 24 horas"
              description="Desative para usar o formato AM/PM."
              checked={use24Hour}
              disabled={busyKey === "clock.use24Hour"}
              onChange={(next) => void saveSetting("clock.use24Hour", next)}
            />
          </div>
        </section>

        <section className="panel settings-panel" aria-label="Áudio">
          <header className="panel__top">
            <div>
              <span className="eyebrow">Áudio</span>
              <h2>Volume e saída</h2>
            </div>
            <Icon name="speaker" />
          </header>

          <div className="settings-list">
            <label className="slider-field" htmlFor="master-volume">
              <span className="slider-field__header">
                <span>Volume geral</span>
                <strong>{Math.round(masterVolume * 100)}%</strong>
              </span>
              <input
                id="master-volume"
                className="range"
                type="range"
                min={0}
                max={100}
                step={1}
                value={Math.round(masterVolume * 100)}
                disabled={busyKey === "audio.masterVolume"}
                onChange={(event) =>
                  void saveSetting("audio.masterVolume", Number(event.target.value) / 100)
                }
              />
              <span className="field__hint">
                Aplicado a alarmes, timers e pré-escuta; nunca altera arquivos originais.
              </span>
            </label>

            <label className="slider-field" htmlFor="preview-volume">
              <span className="slider-field__header">
                <span>Volume da pré-escuta</span>
                <strong>{Math.round(previewVolume * 100)}%</strong>
              </span>
              <input
                id="preview-volume"
                className="range"
                type="range"
                min={0}
                max={100}
                step={1}
                value={Math.round(previewVolume * 100)}
                disabled={busyKey === "audio.previewVolume"}
                onChange={(event) =>
                  void saveSetting("audio.previewVolume", Number(event.target.value) / 100)
                }
              />
              <span className="field__hint">
                Volume inicial da pré-escuta na biblioteca, independente dos alarmes.
              </span>
            </label>
          </div>

          <div className="device-list">
            <div className="device-list__head">
              <span className="eyebrow">Dispositivos de saída</span>
              <Button variant="ghost" icon="refresh" onClick={() => void onReloadDevices()}>
                Atualizar
              </Button>
            </div>
            {devices.length === 0 ? (
              <p className="muted">
                Nenhum dispositivo de saída foi reportado pelo sistema. O Klok usará o padrão do
                sistema operacional.
              </p>
            ) : (
              <ul>
                {devices.map((device) => (
                  <li key={device.id}>
                    <span className="device-list__name">{device.name}</span>
                    {device.isDefault ? <Badge tone="good">Padrão</Badge> : null}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </section>

        <section className="panel settings-panel" aria-label="Comportamento">
          <header className="panel__top">
            <div>
              <span className="eyebrow">Comportamento</span>
              <h2>Janela, notificações e timers</h2>
            </div>
            <Icon name="bell" />
          </header>

          <div className="settings-list">
            <Toggle
              label="Fechar para a bandeja"
              description="Ao fechar a janela, o Klok continua rodando na bandeja para disparar alarmes. Use “Sair” no menu da bandeja para encerrar."
              checked={closeToTray}
              disabled={busyKey === "behavior.closeToTray"}
              onChange={(next) => void saveSetting("behavior.closeToTray", next)}
            />
            <Toggle
              label="Notificações do sistema"
              description="Mostra uma notificação local quando um alarme dispara."
              checked={notifications}
              disabled={busyKey === "behavior.notifications"}
              onChange={(next) => void saveSetting("behavior.notifications", next)}
            />
            <Toggle
              label="Iniciar com o sistema"
              description={
                platformStatus?.autostart.supported
                  ? platformStatus.autostart.detail
                  : "Inicialização automática não é suportada neste ambiente."
              }
              checked={platformStatus?.autostart.enabled ?? false}
              disabled={
                busyKey === "autostart" || !(platformStatus?.autostart.supported ?? false)
              }
              onChange={(next) => void toggleAutostart(next)}
            />
          </div>

          <div className="field">
            <label className="field__label" htmlFor="timer-max-active">
              Máximo de timers ativos
            </label>
            <select
              id="timer-max-active"
              className="input"
              value={maxActive}
              disabled={busyKey === "timer.maxActive"}
              onChange={(event) => void saveSetting("timer.maxActive", Number(event.target.value))}
            >
              {[1, 3, 5, 10, 20].map((limit) => (
                <option key={limit} value={limit}>
                  {limit} timer{limit === 1 ? "" : "s"}
                </option>
              ))}
            </select>
            <span className="field__hint">
              Limite de timers em preparação, execução ou pausa. Timers concluídos não contam.
            </span>
          </div>
        </section>

        <section className="panel settings-panel" aria-label="Backup e dados">
          <header className="panel__top">
            <div>
              <span className="eyebrow">Backup e dados</span>
              <h2>Exportar e importar</h2>
            </div>
            <Icon name="download" />
          </header>

          <p className="muted">
            O arquivo JSON versionado inclui alarmes, referências da biblioteca, playlists e
            ajustes. Os arquivos de áudio originais não são copiados e timers em andamento não
            fazem parte do backup.
          </p>

          <div className="backup-actions">
            <Button
              variant="secondary"
              icon="download"
              disabled={backupBusy}
              onClick={() => void handleExportBackup()}
            >
              {backupBusy ? "Aguarde…" : "Exportar backup…"}
            </Button>
            <Button
              variant="secondary"
              icon="upload"
              disabled={backupBusy}
              onClick={() => void handleSelectImport()}
            >
              Importar backup…
            </Button>
          </div>

          {importPath && importPreview ? (
            <div className="backup-confirm" role="alertdialog" aria-label="Confirmar importação">
              <strong>Confirmar importação?</strong>
              <p>
                O arquivo <span className="mono">{importPath}</span> substituirá todos os
                alarmes, referências da biblioteca, playlists e ajustes atuais.
              </p>
              <ul className="check-list">
                <li>{importPreview.alarms} alarme(s)</li>
                <li>{importPreview.media} referência(s) de mídia</li>
                <li>{importPreview.playlists} playlist(s)</li>
                <li>{importPreview.settings} ajuste(s)</li>
              </ul>
              <p className="hint-text">
                Exportado em {importPreview.exportedAt} pelo Klok {importPreview.appVersion}.
              </p>
              <div className="backup-actions">
                <Button
                  variant="primary"
                  icon="upload"
                  disabled={backupBusy}
                  onClick={() => void confirmImport()}
                >
                  {backupBusy ? "Importando…" : "Confirmar importação"}
                </Button>
                <Button variant="ghost" disabled={backupBusy} onClick={cancelImport}>
                  Cancelar
                </Button>
              </div>
            </div>
          ) : null}

          <p className="hint-text">
            Arquivos de backup são lidos e gravados somente no caminho escolhido por você.
          </p>
        </section>

        <section className="panel settings-panel" aria-label="Plataforma e diagnóstico">
          <header className="panel__top">
            <div>
              <span className="eyebrow">Plataforma</span>
              <h2>Agendador e diagnóstico</h2>
            </div>
            <Icon name="settings" />
          </header>

          {platformStatus ? (
            <>
              <dl className="status-grid">
                <div>
                  <dt>Versão</dt>
                  <dd>{platformStatus.appVersion}</dd>
                </div>
                <div>
                  <dt>Sistema</dt>
                  <dd>
                    {platformStatus.os} · {platformStatus.arch}
                  </dd>
                </div>
                <div>
                  <dt>Sessão</dt>
                  <dd>{platformStatus.sessionType}</dd>
                </div>
                <div>
                  <dt>Bandeja</dt>
                  <dd>
                    <Badge tone={platformStatus.traySupported ? "good" : "warn"}>
                      {platformStatus.traySupported ? "Disponível" : "Indisponível"}
                    </Badge>
                  </dd>
                </div>
                <div>
                  <dt>Notificações</dt>
                  <dd>{platformStatus.notificationsDetail}</dd>
                </div>
                <div>
                  <dt>Autostart</dt>
                  <dd>{platformStatus.autostart.detail}</dd>
                </div>
                <div>
                  <dt>systemd --user</dt>
                  <dd>
                    <Badge tone={platformStatus.systemdUserAvailable ? "good" : "warn"}>
                      {platformStatus.systemdUserAvailable ? "Disponível" : "Indisponível"}
                    </Badge>
                  </dd>
                </div>
                <div>
                  <dt>Fuso</dt>
                  <dd>{timezoneId}</dd>
                </div>
              </dl>

              <div className="scheduler-card">
                <div className="panel__top">
                  <div>
                    <span className="eyebrow">Agendador de alarmes</span>
                    <strong>{platformStatus.scheduler.backend}</strong>
                  </div>
                  <Badge tone={platformStatus.scheduler.native ? "good" : "warn"}>
                    {platformStatus.scheduler.native ? "Nativo" : "Fallback"}
                  </Badge>
                </div>
                <p className="muted">{platformStatus.scheduler.detail}</p>
                <ul className="check-list">
                  <li>
                    <Icon name={platformStatus.scheduler.survivesProcessExit ? "check" : "close"} size={15} />
                    Alarmes continuam agendados com o Klok fechado
                  </li>
                  <li>
                    <Icon name={platformStatus.scheduler.wakeFromSuspend ? "check" : "close"} size={15} />
                    Acordar o computador da suspensão
                  </li>
                </ul>
                <Button
                  variant="secondary"
                  icon="refresh"
                  disabled={reconciling}
                  onClick={() => void runReconcile()}
                >
                  {reconciling ? "Reconciliando…" : "Reconciliar alarmes agora"}
                </Button>
                {report ? (
                  <div className="notice notice--info" role="status">
                    <p>
                      {report.scheduled} agendado(s) · {report.cancelled} cancelado(s) ·{" "}
                      {report.due} vencido(s)
                      {report.failures.length > 0
                        ? ` · ${report.failures.length} falha(s): ${report.failures.join("; ")}`
                        : ""}
                    </p>
                  </div>
                ) : null}
              </div>

              <dl className="path-list">
                <div>
                  <dt>Pasta de dados</dt>
                  <dd title={platformStatus.dataDir}>{platformStatus.dataDir}</dd>
                </div>
                <div>
                  <dt>Banco SQLite</dt>
                  <dd title={platformStatus.databasePath}>{platformStatus.databasePath}</dd>
                </div>
              </dl>

              {platformStatus.notes.length > 0 ? (
                <div className="notice notice--warn" role="status">
                  <div>
                    <strong>Observações do ambiente</strong>
                    <ul>
                      {platformStatus.notes.map((note) => (
                        <li key={note}>{note}</li>
                      ))}
                    </ul>
                  </div>
                </div>
              ) : null}
            </>
          ) : (
            <p className="muted">Status da plataforma indisponível.</p>
          )}

          <div className="privacy-note">
            <Icon name="check" size={16} />
            <p>
              Todos os dados ficam somente neste computador. O Klok não exige conta e não envia
              dados para a internet.
            </p>
          </div>
        </section>
      </div>
    </div>
  );
}
