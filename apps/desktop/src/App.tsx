import { useCallback, useEffect, useState } from "react";

import { AlarmOverlay } from "./components/AlarmOverlay";
import { Icon, LoadingState } from "./components/Ui";
import {
  DEFAULT_SETTINGS,
  dismissAlarm,
  errorMessage,
  getAudioState,
  getClock,
  getPlatformStatus,
  getSettings,
  listActiveAlarms,
  listAlarms,
  listAudioDevices,
  listMedia,
  listPlaylists,
  onAlarmError,
  onAlarmRinging,
  onSchedulerReconciled,
  onTimerCompleted,
  setAlarmVolume,
  snoozeAlarm,
  stopTimerAlert,
  type ActiveAlarmDto,
  type AlarmDto,
  type AudioDeviceDto,
  type AudioStateDto,
  type ClockDto,
  type MediaDto,
  type PlatformStatusDto,
  type PlaylistDto,
  type SettingsMap,
} from "./lib/api";
import { NAV_ITEMS, type PageId } from "./lib/navigation";
import { resolveLocalTimezone } from "./lib/time";
import { AlarmsPage } from "./pages/AlarmsPage";
import { ClockPage } from "./pages/ClockPage";
import { LibraryPage } from "./pages/LibraryPage";
import { SettingsPage } from "./pages/SettingsPage";
import { StopwatchPage } from "./pages/StopwatchPage";
import { TimerPage } from "./pages/TimerPage";

function TimerAlertBanner({
  timerId,
  busy,
  onStop,
}: {
  timerId: string;
  busy: boolean;
  onStop: () => void;
}) {
  return (
    <div className="timer-alert" role="alert">
      <div className="timer-alert__info">
        <span className="pulse-dot" aria-hidden="true" />
        <div>
          <strong>Timer concluído.</strong>
          <p>O alerta sonoro está tocando até você pará-lo.</p>
        </div>
      </div>
      <button
        type="button"
        className="btn btn--primary"
        disabled={busy}
        onClick={onStop}
        data-timer-id={timerId}
      >
        <Icon name="stop" size={16} />
        <span>{busy ? "Parando…" : "Parar alerta"}</span>
      </button>
    </div>
  );
}

export function App() {
  const [page, setPage] = useState<PageId>("clock");
  const [booted, setBooted] = useState(false);
  const [now, setNow] = useState(() => new Date());
  const [clockInfo, setClockInfo] = useState<ClockDto | null>(null);

  const [settings, setSettings] = useState<SettingsMap>(DEFAULT_SETTINGS);
  const [alarms, setAlarms] = useState<AlarmDto[]>([]);
  const [alarmsLoading, setAlarmsLoading] = useState(true);
  const [alarmsError, setAlarmsError] = useState<string | null>(null);

  const [media, setMedia] = useState<MediaDto[]>([]);
  const [playlists, setPlaylists] = useState<PlaylistDto[]>([]);
  const [mediaLoading, setMediaLoading] = useState(true);
  const [mediaError, setMediaError] = useState<string | null>(null);

  const [platformStatus, setPlatformStatus] = useState<PlatformStatusDto | null>(null);
  const [devices, setDevices] = useState<AudioDeviceDto[]>([]);
  const [settingsError, setSettingsError] = useState<string | null>(null);

  const [audio, setAudio] = useState<AudioStateDto | null>(null);
  const [activeAlarms, setActiveAlarms] = useState<ActiveAlarmDto[]>([]);
  const [overlayBusy, setOverlayBusy] = useState(false);
  const [overlayError, setOverlayError] = useState<string | null>(null);

  const [toastError, setToastError] = useState<string | null>(null);
  const [timerRefresh, setTimerRefresh] = useState(0);
  const [timerAlerts, setTimerAlerts] = useState<string[]>([]);
  const [stoppingAlert, setStoppingAlert] = useState(false);

  const [createRequested, setCreateRequested] = useState(0);

  const refreshAlarms = useCallback(async () => {
    try {
      const data = await listAlarms();
      setAlarms(data);
      setAlarmsError(null);
    } catch (caught) {
      setAlarmsError(errorMessage(caught));
    } finally {
      setAlarmsLoading(false);
    }
  }, []);

  const refreshMedia = useCallback(async () => {
    try {
      const [mediaData, playlistData] = await Promise.all([listMedia(), listPlaylists()]);
      setMedia(mediaData);
      setPlaylists(playlistData);
      setMediaError(null);
    } catch (caught) {
      setMediaError(errorMessage(caught));
    } finally {
      setMediaLoading(false);
    }
  }, []);

  const refreshAudio = useCallback(async () => {
    try {
      setAudio(await getAudioState());
    } catch {
      // Audio state is auxiliary; failures surface through actions that need it.
    }
  }, []);

  const refreshActive = useCallback(async () => {
    try {
      setActiveAlarms(await listActiveAlarms());
    } catch (caught) {
      setToastError(errorMessage(caught));
    }
  }, []);

  const refreshDevices = useCallback(async () => {
    try {
      setDevices(await listAudioDevices());
    } catch (caught) {
      setSettingsError(errorMessage(caught));
    }
  }, []);

  const refreshSettings = useCallback(async () => {
    try {
      const [settingsData, status, audioDevices] = await Promise.all([
        getSettings(),
        getPlatformStatus(),
        listAudioDevices(),
      ]);
      setSettings(settingsData);
      setPlatformStatus(status);
      setDevices(audioDevices);
      setSettingsError(null);
    } catch (caught) {
      setSettingsError(errorMessage(caught));
    }
  }, []);

  const refreshAll = useCallback(async () => {
    await Promise.all([
      refreshSettings(),
      refreshAlarms(),
      refreshMedia(),
      refreshAudio(),
      refreshActive(),
    ]);
    try {
      setClockInfo(await getClock());
    } catch {
      setClockInfo(null);
    }
  }, [refreshActive, refreshAlarms, refreshAudio, refreshMedia, refreshSettings]);

  useEffect(() => {
    let cancelled = false;
    queueMicrotask(() => {
      void refreshAll().finally(() => {
        if (!cancelled) setBooted(true);
      });
    });
    return () => {
      cancelled = true;
    };
  }, [refreshAll]);

  useEffect(() => {
    // One update per second is enough for the clock; 4 Hz re-rendered the whole
    // tree and kept WebKitGTK noticeably busier while idle.
    const tick = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(tick);
  }, []);

  useEffect(() => {
    let cancelled = false;
    const refreshClock = async () => {
      try {
        const info = await getClock();
        if (!cancelled) setClockInfo(info);
      } catch {
        // Keep the local fallback clock.
      }
    };
    const interval = window.setInterval(() => void refreshClock(), 30_000);
    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const register = async () => {
      const registered = await Promise.all([
        onAlarmRinging(() => {
          void refreshActive();
          void refreshAudio();
          void refreshAlarms();
        }),
        onAlarmError((message) => setToastError(message)),
        onSchedulerReconciled(() => {
          void refreshAlarms();
        }),
        onTimerCompleted((payload) => {
          setTimerAlerts((ids) =>
            ids.includes(payload.timerId) ? ids : [...ids, payload.timerId],
          );
          setAudio(payload.audio);
          setTimerRefresh((value) => value + 1);
        }),
      ]);
      if (disposed) {
        for (const unlisten of registered) unlisten();
      } else {
        unlisteners.push(...registered);
      }
    };
    void register().catch((caught: unknown) => {
      setToastError(errorMessage(caught));
    });
    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [refreshActive, refreshAlarms, refreshAudio]);

  const navigate = useCallback((next: PageId) => {
    setPage(next);
    if (next !== "alarms") setCreateRequested(0);
  }, []);

  const requestNewAlarm = useCallback(() => {
    setPage("alarms");
    setCreateRequested((value) => value + 1);
  }, []);

  const handleDismiss = useCallback(
    async (occurrenceId: string) => {
      setOverlayBusy(true);
      setOverlayError(null);
      try {
        await dismissAlarm(occurrenceId);
        await Promise.all([refreshActive(), refreshAlarms(), refreshAudio()]);
      } catch (caught) {
        setOverlayError(errorMessage(caught));
      } finally {
        setOverlayBusy(false);
      }
    },
    [refreshActive, refreshAlarms, refreshAudio],
  );

  const handleSnooze = useCallback(
    async (occurrenceId: string, minutes?: number) => {
      setOverlayBusy(true);
      setOverlayError(null);
      try {
        await snoozeAlarm(occurrenceId, minutes);
        await Promise.all([refreshActive(), refreshAlarms(), refreshAudio()]);
      } catch (caught) {
        setOverlayError(errorMessage(caught));
      } finally {
        setOverlayBusy(false);
      }
    },
    [refreshActive, refreshAlarms, refreshAudio],
  );

  const handleAlarmVolume = useCallback(async (occurrenceId: string, volume: number) => {
    setOverlayError(null);
    try {
      setAudio(await setAlarmVolume(occurrenceId, volume));
    } catch (caught) {
      setOverlayError(errorMessage(caught));
    }
  }, []);

  const clearTimerAlert = useCallback((timerId: string) => {
    setTimerAlerts((ids) => ids.filter((id) => id !== timerId));
  }, []);

  const timerAlertId = timerAlerts[0] ?? null;

  const handleStopTimerAlert = useCallback(async () => {
    if (!timerAlertId) return;
    setStoppingAlert(true);
    try {
      await stopTimerAlert(timerAlertId);
      clearTimerAlert(timerAlertId);
      setTimerRefresh((value) => value + 1);
      await refreshAudio();
    } catch (caught) {
      setToastError(errorMessage(caught));
    } finally {
      setStoppingAlert(false);
    }
  }, [clearTimerAlert, refreshAudio, timerAlertId]);

  const handleSettingsChanged = useCallback((updated: SettingsMap) => {
    setSettings(updated);
    void refreshAudio();
  }, [refreshAudio]);

  const handlePlatformChanged = useCallback((status: PlatformStatusDto) => {
    setPlatformStatus(status);
  }, []);

  const timezoneId = clockInfo?.timezoneId ?? resolveLocalTimezone();
  const offsetSeconds =
    clockInfo?.utcOffsetSeconds ?? -now.getTimezoneOffset() * 60;
  const previewVolume =
    typeof settings["audio.previewVolume"] === "number"
      ? (settings["audio.previewVolume"] as number)
      : 0.7;
  const maxActive =
    typeof settings["timer.maxActive"] === "number"
      ? Math.round(settings["timer.maxActive"] as number)
      : 5;

  const schedulerNative = platformStatus?.scheduler.native ?? false;
  const schedulerShort = platformStatus
    ? schedulerNative
      ? "Agendador nativo"
      : "Fallback em processo"
    : "Verificando agendador…";

  return (
    <div className="app-shell">
      <a className="skip-link" href="#main-content">
        Pular para o conteúdo
      </a>

      <aside className="sidebar" aria-label="Navegação principal">
        <div className="brand">
          <span className="brand__mark" aria-hidden="true">
            <Icon name="clock" size={20} />
          </span>
          <div>
            <span className="brand__name">Klok</span>
            <span className="brand__tag">Tempo, local e sob controle</span>
          </div>
        </div>

        <nav className="nav" aria-label="Seções do Klok">
          {NAV_ITEMS.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`nav__item ${page === item.id ? "is-active" : ""}`.trim()}
              aria-current={page === item.id ? "page" : undefined}
              title={item.description}
              onClick={() => navigate(item.id)}
            >
              <Icon name={item.icon} size={19} />
              <span>{item.label}</span>
            </button>
          ))}
        </nav>

        <div className="sidebar__footer">
          <button
            type="button"
            className={`status-pill ${schedulerNative ? "status-pill--good" : "status-pill--warn"}`}
            onClick={() => navigate("settings")}
            title="Abrir ajustes da plataforma"
          >
            <span className="status-pill__dot" aria-hidden="true" />
            <span>{schedulerShort}</span>
          </button>
          {platformStatus ? (
            <span className="sidebar__version">Klok {platformStatus.appVersion}</span>
          ) : null}
          <span className="sidebar__note">Dados somente neste computador</span>
        </div>
      </aside>

      <div className="workspace">
        <header className="topbar">
          <div className="topbar__context">
            <span className="topbar__eyebrow">
              {NAV_ITEMS.find((item) => item.id === page)?.description}
            </span>
            <strong className="topbar__title">
              {NAV_ITEMS.find((item) => item.id === page)?.label}
            </strong>
          </div>
          <div className="topbar__clock" aria-label="Hora atual">
            <Icon name="clock" size={15} />
            <time>{now.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" })}</time>
          </div>
        </header>

        <main id="main-content" className="main" tabIndex={-1}>
          {timerAlertId ? (
            <TimerAlertBanner
              timerId={timerAlertId}
              busy={stoppingAlert}
              onStop={() => void handleStopTimerAlert()}
            />
          ) : null}

          {!booted ? (
            <LoadingState label="Carregando Klok…" />
          ) : page === "clock" ? (
            <ClockPage
              now={now}
              timezoneId={timezoneId}
              offsetSeconds={offsetSeconds}
              settings={settings}
              alarms={alarms}
              platformStatus={platformStatus}
              onNavigate={navigate}
              onNewAlarm={requestNewAlarm}
            />
          ) : page === "alarms" ? (
            <AlarmsPage
              alarms={alarms}
              media={media}
              loading={alarmsLoading}
              error={alarmsError}
              now={now}
              timezoneId={timezoneId}
              createRequested={createRequested}
              onReload={refreshAlarms}
              onChanged={() => {
                void refreshAlarms();
                void refreshMedia();
              }}
            />
          ) : page === "timer" ? (
            <TimerPage
              refreshSignal={timerRefresh}
              maxActive={maxActive}
              onAlertCleared={clearTimerAlert}
            />
          ) : page === "stopwatch" ? (
            <StopwatchPage />
          ) : page === "library" ? (
            <LibraryPage
              media={media}
              playlists={playlists}
              audio={audio}
              loading={mediaLoading}
              error={mediaError}
              previewVolume={previewVolume}
              onReload={refreshMedia}
              onAudioChanged={() => void refreshAudio()}
            />
          ) : (
            <SettingsPage
              settings={settings}
              platformStatus={platformStatus}
              devices={devices}
              loading={!platformStatus}
              error={settingsError}
              now={now}
              timezoneId={timezoneId}
              offsetSeconds={offsetSeconds}
              onReload={refreshSettings}
              onSettingsChanged={handleSettingsChanged}
              onPlatformChanged={handlePlatformChanged}
              onReloadDevices={refreshDevices}
              onImported={refreshAll}
            />
          )}
        </main>
      </div>

      {activeAlarms.length > 0 ? (
        <AlarmOverlay
          alarms={activeAlarms}
          audio={audio}
          now={now}
          busy={overlayBusy}
          error={overlayError}
          onDismiss={(id) => void handleDismiss(id)}
          onSnooze={(id, minutes) => void handleSnooze(id, minutes)}
          onVolume={(id, volume) => void handleAlarmVolume(id, volume)}
        />
      ) : null}

      {toastError ? (
        <div className="toast toast--error" role="alert">
          <div>
            <strong>Erro</strong>
            <p>{toastError}</p>
          </div>
          <button
            type="button"
            className="icon-btn"
            aria-label="Fechar mensagem de erro"
            onClick={() => setToastError(null)}
          >
            <Icon name="close" size={16} />
          </button>
        </div>
      ) : null}
    </div>
  );
}
