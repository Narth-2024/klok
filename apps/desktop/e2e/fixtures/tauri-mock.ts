export interface TauriMockOptions {
  appVersion?: string;
}

export interface KlokE2EApi {
  emit(event: string, payload?: unknown): void;
  calls(): Array<{ command: string; args: Record<string, unknown> }>;
  state(): Record<string, unknown>;
  setNextOpen(value: string | string[] | null): void;
  setNextSave(value: string | null): void;
  failNext(command: string, message: string): void;
  pushActiveAlarm(): void;
  completeTimer(timerId: string): void;
  listenerCount(event: string): number;
}

declare global {
  interface Window {
    __KLOK_E2E__: KlokE2EApi;
  }
}

/**
 * Browser-side stand-in for the Tauri IPC boundary.
 *
 * It is installed with `page.addInitScript` and must remain fully
 * self-contained: Playwright serializes the function body into the page.
 */
export function installTauriMock(options: TauriMockOptions = {}) {
  const appVersion = options.appVersion ?? "1.0.0";
  const isoNow = () => new Date().toISOString();
  const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

  const pad = (value: number) => String(value).padStart(2, "0");
  const localDateString = (date: Date) =>
    `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
  const localTimeString = (date: Date) =>
    `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
  const localDateTimeString = (date: Date) => `${localDateString(date)}T${localTimeString(date)}`;

  let nextId = 1;
  const uuid = () => {
    if (typeof crypto !== "undefined" && "randomUUID" in crypto) return crypto.randomUUID();
    const suffix = String(nextId++).padStart(12, "0");
    return `00000000-0000-4000-8000-${suffix}`;
  };

  const settings: Record<string, unknown> = {
    "clock.showSeconds": true,
    "clock.showDate": true,
    "clock.use24Hour": true,
    "audio.masterVolume": 1.0,
    "audio.previewVolume": 0.7,
    "behavior.closeToTray": false,
    "behavior.notifications": true,
    "timer.maxActive": 5,
  };

  const makeOccurrence = (alarmId: string, localTime = "07:00:00", offsetMs = 3_600_000) => {
    const trigger = new Date(Date.now() + offsetMs);
    return {
      id: uuid(),
      alarmId,
      scheduledAtUtc: trigger.toISOString(),
      triggerAtUtc: trigger.toISOString(),
      localDatetime: `${localDateString(trigger)}T${localTime}`,
      timezoneId: "UTC",
      status: "scheduled",
      firedAt: null,
      dismissedAt: null,
      snoozedUntilUtc: null,
    };
  };

  const makeAlarm = (
    title: string,
    localTime: string,
    recurrence: { type: "weekly"; days: number[] } | { type: "once"; date: string },
    overrides: Record<string, unknown> = {},
  ) => {
    const id = uuid();
    const created = isoNow();
    return {
      id,
      title,
      enabled: true,
      localTime,
      timezoneId: "UTC",
      recurrence,
      soundId: null,
      volume: 0.75,
      fadeInMs: 0,
      snoozeMinutes: 9,
      createdAt: created,
      updatedAt: created,
      nextOccurrence: makeOccurrence(id, localTime.length === 5 ? `${localTime}:00` : localTime),
      ...overrides,
    };
  };

  const media = [
    {
      id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
      path: "/home/demo/Música/sino-da-manha.wav",
      canonicalPath: "/home/demo/Música/sino-da-manha.wav",
      title: "Sino da manhã",
      artist: "Klok Studio",
      album: "Despertar",
      durationMs: 42_000,
      format: "wav",
      availability: "available",
      fileSizeBytes: 740_000,
      modifiedAtUtc: "2026-12-01T10:00:00.000Z",
      createdAt: "2026-12-01T10:00:00.000Z",
      updatedAt: "2026-12-01T10:00:00.000Z",
    },
    {
      id: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
      path: "/home/demo/Música/chuva-suave.mp3",
      canonicalPath: "/home/demo/Música/chuva-suave.mp3",
      title: "Chuva suave",
      artist: "Klok Studio",
      album: "Foco",
      durationMs: 125_000,
      format: "mp3",
      availability: "available",
      fileSizeBytes: 2_010_000,
      modifiedAtUtc: "2026-12-01T10:00:00.000Z",
      createdAt: "2026-12-01T10:00:00.000Z",
      updatedAt: "2026-12-01T10:00:00.000Z",
    },
  ];

  let alarms: Array<ReturnType<typeof makeAlarm>> = [
    makeAlarm("Acordar", "07:00", { type: "weekly", days: [1, 2, 3, 4, 5] }, {
      id: "11111111-1111-4111-8111-111111111111",
      soundId: media[0].id,
      nextOccurrence: {
        id: "22222222-2222-4222-8222-222222222222",
        alarmId: "11111111-1111-4111-8111-111111111111",
        scheduledAtUtc: "2026-12-23T10:00:00.000Z",
        triggerAtUtc: "2026-12-23T10:00:00.000Z",
        localDatetime: "2026-12-23T07:00:00",
        timezoneId: "America/Sao_Paulo",
        status: "scheduled",
        firedAt: null,
        dismissedAt: null,
        snoozedUntilUtc: null,
      },
    }),
  ];

  let playlists = [
    {
      id: "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
      name: "Manhã",
      items: [media[0].id, media[1].id],
      createdAt: "2026-12-01T10:00:00.000Z",
      updatedAt: "2026-12-01T10:00:00.000Z",
    },
  ];

  const audio: {
    preview: { path: string; volume: number; fadeInMs: number } | null;
    activeAlarm: Record<string, unknown> | null;
    queuedAlarms: string[];
    masterVolume: number;
  } = { preview: null, activeAlarm: null, queuedAlarms: [], masterVolume: 1 };

  let platform = {
    os: "linux",
    arch: "x86_64",
    sessionType: "wayland",
    systemdUserAvailable: true,
    autostart: {
      supported: true,
      enabled: false,
      path: "/home/demo/.config/autostart/com.klok.desktop.desktop",
      detail: "Arquivo XDG de autostart disponível.",
    },
    traySupported: true,
    notificationsSupported: true,
    notificationsDetail: "notify-send disponível.",
    notes: [],
    scheduler: {
      backend: "linux_systemd_user",
      native: true,
      survivesProcessExit: true,
      wakeFromSuspend: false,
      detail: "Unidades transitórias por usuário.",
    },
    dataDir: "/home/demo/.local/share/com.klok.desktop",
    databasePath: "/home/demo/.local/share/com.klok.desktop/klok.sqlite3",
    appVersion,
  };

  let timers: Array<Record<string, unknown>> = [];
  let stopwatch = { state: "idle", elapsedMs: 0, currentLapMs: 0, lapsMs: [] as number[] };
  let active: Array<Record<string, unknown>> = [];
  const calls: Array<{ command: string; args: Record<string, unknown> }> = [];
  const failures = new Map<string, string>();
  let nextOpen: string | string[] | null = null;
  let nextSave: string | null = null;

  const callbacks = new Map<number, (event: unknown) => void>();
  const listeners = new Map<string, Map<number, number>>();
  let nextCallbackId = 1;
  let nextEventId = 1;

  const emit = (event: string, payload?: unknown) => {
    const handlers = listeners.get(event);
    if (!handlers) return;
    for (const [eventId, callbackId] of [...handlers.entries()]) {
      const callback = callbacks.get(callbackId);
      if (callback) callback({ event, id: eventId, payload });
    }
  };

  const activeAlarmEntry = (alarm: (typeof alarms)[number]) => ({
    occurrence:
      alarm.nextOccurrence ??
      ({
        id: uuid(),
        alarmId: alarm.id,
        scheduledAtUtc: isoNow(),
        triggerAtUtc: isoNow(),
        localDatetime: `${localDateString(new Date())}T${alarm.localTime}`,
        timezoneId: alarm.timezoneId,
        status: "firing",
        firedAt: isoNow(),
        dismissedAt: null,
        snoozedUntilUtc: null,
      } as const),
    alarm,
    snoozeMinutes: alarm.snoozeMinutes,
    volume: alarm.volume,
    fadeInMs: alarm.fadeInMs,
  });

  const clock = () => {
    const now = new Date();
    const offsetSeconds = -now.getTimezoneOffset() * 60;
    const sign = offsetSeconds >= 0 ? "+" : "-";
    const abs = Math.abs(offsetSeconds);
    const timezoneId = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    return {
      utcIso: now.toISOString(),
      localIso: `${localDateTimeString(now)}${sign}${pad(Math.floor(abs / 3600))}:${pad(Math.floor((abs % 3600) / 60))}`,
      localDate: localDateString(now),
      localTime: localTimeString(now),
      weekdayIso: now.getDay() === 0 ? 7 : now.getDay(),
      timezoneId,
      utcOffsetSeconds: offsetSeconds,
      unixTimestampMs: now.getTime(),
    };
  };

  const backupSummary = () => ({
    exportedAt: isoNow(),
    appVersion,
    alarms: alarms.length,
    media: media.length,
    playlists: playlists.length,
    settings: Object.keys(settings).length,
  });

  const timerRemaining = (timer: Record<string, unknown>) => {
    if (timer.state !== "running" || typeof timer.startedAtUtc !== "string") {
      return timer.remainingMs as number;
    }
    const elapsed = Math.max(0, Date.now() - Date.parse(timer.startedAtUtc));
    return Math.max(0, (timer.remainingMs as number) - elapsed);
  };

  const syncTimer = (timer: Record<string, unknown>) => {
    if (timer.state === "running") timer.remainingMs = timerRemaining(timer);
  };

  const invokeMock = async (command: string, args: Record<string, unknown> = {}) => {
    calls.push({ command, args: clone(args) });
    const failure = failures.get(command);
    if (failure) {
      failures.delete(command);
      throw { code: "internal", category: "internal", message: failure };
    }

    switch (command) {
      case "plugin:event|listen": {
        const event = String(args.event);
        const callbackId = Number(args.handler);
        const eventId = nextEventId++;
        let handlers = listeners.get(event);
        if (!handlers) {
          handlers = new Map();
          listeners.set(event, handlers);
        }
        handlers.set(eventId, callbackId);
        return eventId;
      }
      case "plugin:event|unlisten": {
        const event = String(args.event);
        const handlers = listeners.get(event);
        handlers?.delete(Number(args.eventId));
        if (handlers && handlers.size === 0) listeners.delete(event);
        return null;
      }
      case "plugin:event|emit":
        emit(String(args.event), args.payload);
        return null;
      case "plugin:dialog|open":
        return nextOpen;
      case "plugin:dialog|save":
        return nextSave;

      case "clock_get_current":
        return clock();
      case "settings_get_all":
        return clone(settings);
      case "settings_set": {
        const key = String(args.key);
        settings[key] = args.value;
        if (key === "audio.masterVolume" && typeof args.value === "number") {
          audio.masterVolume = args.value;
        }
        return clone(settings);
      }
      case "platform_get_status":
        return clone(platform);
      case "platform_set_autostart":
        platform = {
          ...platform,
          autostart: { ...platform.autostart, enabled: Boolean(args.enabled) },
        };
        return clone(platform);
      case "scheduler_reconcile":
        return { now: isoNow(), scheduled: alarms.filter((a) => a.enabled).length, cancelled: 0, due: 0, failures: [] };

      case "alarms_list":
        return clone(alarms);
      case "alarm_save": {
        const input = args.input as Record<string, unknown>;
        const existingIndex = alarms.findIndex((alarm) => alarm.id === input.id);
        const now = isoNow();
        if (existingIndex >= 0) {
          const existing = alarms[existingIndex];
          const nextOccurrence = input.enabled
            ? makeOccurrence(existing.id, String(input.localTime))
            : null;
          alarms[existingIndex] = {
            ...existing,
            ...input,
            id: existing.id,
            createdAt: existing.createdAt,
            updatedAt: now,
            nextOccurrence,
          } as (typeof alarms)[number];
        } else {
          const id = uuid();
          alarms.push({
            id,
            title: input.title as string,
            enabled: Boolean(input.enabled),
            localTime: input.localTime as string,
            timezoneId: input.timezoneId as string,
            recurrence: input.recurrence as { type: "weekly"; days: number[] },
            soundId: (input.soundId as string | null) ?? null,
            volume: Number(input.volume),
            fadeInMs: Number(input.fadeInMs),
            snoozeMinutes: Number(input.snoozeMinutes),
            createdAt: now,
            updatedAt: now,
            nextOccurrence: input.enabled
              ? makeOccurrence(id, String(input.localTime))
              : null,
          });
        }
        const saved = alarms.find((alarm) => alarm.id === (input.id ?? alarms[alarms.length - 1].id));
        return clone(saved);
      }
      case "alarm_delete": {
        const id = String(args.id);
        alarms = alarms.filter((alarm) => alarm.id !== id);
        return true;
      }
      case "alarm_set_enabled": {
        const index = alarms.findIndex((alarm) => alarm.id === args.id);
        if (index < 0) throw { code: "not_found", category: "not_found", message: "Alarme não encontrado" };
        const enabled = Boolean(args.enabled);
        alarms[index] = {
          ...alarms[index],
          enabled,
          updatedAt: isoNow(),
          nextOccurrence: enabled
            ? makeOccurrence(alarms[index].id, alarms[index].localTime)
            : null,
        };
        return clone(alarms[index]);
      }
      case "alarm_test_sound": {
        const alarm = alarms.find((item) => item.id === args.alarmId);
        audio.activeAlarm = {
          occurrenceId: `test-${String(args.alarmId)}`,
          source: alarm?.soundId ?? null,
          volume: alarm?.volume ?? 0.75,
          fadeInMs: 0,
          usingFallback: !alarm?.soundId,
          fallbackReason: alarm?.soundId ? null : "missing_source",
        };
        return clone(audio);
      }
      case "alarm_stop_test_sound":
        audio.activeAlarm = null;
        return clone(audio);
      case "alarms_active":
        return clone(active);
      case "alarm_dismiss":
      case "alarm_snooze": {
        active = active.filter((item) => {
          const occurrence = item.occurrence as { id: string };
          return occurrence.id !== args.occurrenceId;
        });
        audio.activeAlarm = null;
        return true;
      }

      case "audio_get_state":
        return clone(audio);
      case "audio_list_devices":
        return [
          { id: "default", name: "Alto-falantes internos", isDefault: true },
          { id: "hdmi", name: "Saída HDMI", isDefault: false },
        ];
      case "audio_preview_media": {
        const item = media.find((entry) => entry.id === args.mediaId);
        if (!item) throw { code: "not_found", category: "not_found", message: "Mídia não encontrada" };
        audio.preview = {
          path: item.path,
          volume: typeof args.volume === "number" ? args.volume : Number(settings["audio.previewVolume"] ?? 0.7),
          fadeInMs: 0,
        };
        return clone(audio);
      }
      case "audio_stop_preview":
        audio.preview = null;
        return clone(audio);
      case "audio_set_master_volume":
        audio.masterVolume = Number(args.volume);
        return clone(audio);
      case "audio_set_alarm_volume": {
        if (audio.activeAlarm) audio.activeAlarm = { ...audio.activeAlarm, volume: args.volume };
        return clone(audio);
      }

      case "media_list": {
        const query = typeof args.query === "string" ? args.query.toLowerCase() : "";
        return clone(
          query
            ? media.filter((item) =>
                [item.title, item.artist, item.album, item.path].some((value) =>
                  value?.toLowerCase().includes(query),
                ),
              )
            : media,
        );
      }
      case "media_import": {
        const paths = Array.isArray(args.paths) ? (args.paths as string[]) : [];
        const now = isoNow();
        let imported = 0;
        let skipped = 0;
        for (const path of paths) {
          if (media.some((item) => item.canonicalPath === path)) {
            skipped += 1;
            continue;
          }
          const filename = path.split(/[\\/]/).pop() ?? "faixa";
          const extension = filename.includes(".") ? (filename.split(".").pop() ?? "wav") : "wav";
          const title = filename.replace(/\.[^.]+$/, "") || "Faixa";
          media.push({
            id: uuid(),
            path,
            canonicalPath: path,
            title,
            artist: null,
            album: null,
            durationMs: 90_000,
            format: extension.toLowerCase(),
            availability: "available",
            fileSizeBytes: 1_500_000,
            modifiedAtUtc: now,
            createdAt: now,
            updatedAt: now,
          });
          imported += 1;
        }
        const jobId = uuid();
        const progress = {
          jobId,
          phase: "completed",
          rootsTotal: paths.length,
          rootsCompleted: paths.length,
          totalFiles: paths.length,
          processedFiles: paths.length,
          imported,
          updated: 0,
          skipped,
          failed: 0,
          currentPath: null,
        };
        emit("media://scan-progress", progress);
        return {
          jobId,
          rootsScanned: paths.length,
          discovered: paths.length,
          imported,
          updated: 0,
          skipped,
          failed: 0,
          markedMissing: 0,
          startedAt: now,
          finishedAt: now,
        };
      }
      case "media_refresh_availability": {
        const available = media.filter((item) => item.availability === "available").length;
        return {
          checked: media.length,
          available,
          missing: media.length - available,
          unreadable: 0,
          changed: 0,
        };
      }
      case "media_relink": {
        const item = media.find((entry) => entry.id === args.id);
        if (!item) throw { code: "not_found", category: "not_found", message: "Mídia não encontrada" };
        item.path = String(args.path);
        item.canonicalPath = String(args.path);
        item.availability = "available";
        item.updatedAt = isoNow();
        return clone(item);
      }
      case "media_delete": {
        const id = String(args.id);
        const index = media.findIndex((item) => item.id === id);
        if (index < 0) return false;
        media.splice(index, 1);
        for (const playlist of playlists) playlist.items = playlist.items.filter((itemId) => itemId !== id);
        return true;
      }

      case "playlists_list":
        return clone(playlists);
      case "playlist_create": {
        const now = isoNow();
        const playlist = { id: uuid(), name: String(args.name), items: [] as string[], createdAt: now, updatedAt: now };
        playlists.push(playlist);
        return clone(playlist);
      }
      case "playlist_rename": {
        const playlist = playlists.find((item) => item.id === args.id);
        if (!playlist) throw { code: "not_found", category: "not_found", message: "Playlist não encontrada" };
        playlist.name = String(args.name);
        playlist.updatedAt = isoNow();
        return clone(playlist);
      }
      case "playlist_delete": {
        const id = String(args.id);
        playlists = playlists.filter((item) => item.id !== id);
        return true;
      }
      case "playlist_add_item": {
        const playlist = playlists.find((item) => item.id === args.id);
        if (!playlist) throw { code: "not_found", category: "not_found", message: "Playlist não encontrada" };
        if (!playlist.items.includes(String(args.mediaId))) playlist.items.push(String(args.mediaId));
        playlist.updatedAt = isoNow();
        return clone(playlist);
      }
      case "playlist_remove_item": {
        const playlist = playlists.find((item) => item.id === args.id);
        if (!playlist) throw { code: "not_found", category: "not_found", message: "Playlist não encontrada" };
        playlist.items = playlist.items.filter((item) => item !== args.mediaId);
        playlist.updatedAt = isoNow();
        return clone(playlist);
      }
      case "playlist_reorder": {
        const playlist = playlists.find((item) => item.id === args.id);
        if (!playlist) throw { code: "not_found", category: "not_found", message: "Playlist não encontrada" };
        playlist.items = [...(args.itemIds as string[])];
        playlist.updatedAt = isoNow();
        return clone(playlist);
      }

      case "timers_list":
        return clone(timers);
      case "timer_create": {
        const durationMs = Number(args.durationMs);
        const activeCount = timers.filter(
          (timer) => timer.state === "idle" || timer.state === "running" || timer.state === "paused",
        ).length;
        const maxActive = Number(settings["timer.maxActive"] ?? 5);
        if (activeCount >= maxActive) {
          throw {
            code: "validation",
            category: "validation",
            message: `Limite de ${maxActive} timers ativos atingido.`,
          };
        }
        const timer = {
          id: uuid(),
          durationMs,
          state: "idle",
          remainingMs: durationMs,
          startedAtUtc: null,
          pausedAtUtc: null,
          updatedAt: isoNow(),
        };
        timers.push(timer);
        return clone(timer);
      }
      case "timer_start": {
        const timer = timers.find((item) => item.id === args.id);
        if (!timer) throw { code: "not_found", category: "not_found", message: "Timer não encontrado" };
        timer.state = "running";
        timer.startedAtUtc = isoNow();
        timer.updatedAt = isoNow();
        return clone(timer);
      }
      case "timer_pause": {
        const timer = timers.find((item) => item.id === args.id);
        if (!timer) throw { code: "not_found", category: "not_found", message: "Timer não encontrado" };
        syncTimer(timer);
        timer.state = "paused";
        timer.startedAtUtc = null;
        timer.pausedAtUtc = isoNow();
        timer.updatedAt = isoNow();
        return clone(timer);
      }
      case "timer_resume": {
        const timer = timers.find((item) => item.id === args.id);
        if (!timer) throw { code: "not_found", category: "not_found", message: "Timer não encontrado" };
        timer.state = "running";
        timer.startedAtUtc = isoNow();
        timer.pausedAtUtc = null;
        timer.updatedAt = isoNow();
        return clone(timer);
      }
      case "timer_cancel": {
        const timer = timers.find((item) => item.id === args.id);
        if (!timer) throw { code: "not_found", category: "not_found", message: "Timer não encontrado" };
        syncTimer(timer);
        timer.state = "cancelled";
        timer.startedAtUtc = null;
        timer.updatedAt = isoNow();
        return clone(timer);
      }
      case "timer_restart": {
        const timer = timers.find((item) => item.id === args.id);
        if (!timer) throw { code: "not_found", category: "not_found", message: "Timer não encontrado" };
        timer.state = "idle";
        timer.remainingMs = timer.durationMs;
        timer.startedAtUtc = null;
        timer.pausedAtUtc = null;
        timer.updatedAt = isoNow();
        return clone(timer);
      }
      case "timer_stop_alert": {
        const timer = timers.find((item) => item.id === args.id);
        if (!timer) throw { code: "not_found", category: "not_found", message: "Timer não encontrado" };
        if (timer.state === "completed") timer.state = "cancelled";
        timer.updatedAt = isoNow();
        audio.activeAlarm = null;
        return clone(timer);
      }
      case "timer_delete": {
        const id = String(args.id);
        timers = timers.filter((timer) => timer.id !== id);
        return true;
      }

      case "stopwatch_get":
        return clone(stopwatch);
      case "stopwatch_start":
        stopwatch = { ...stopwatch, state: "running" };
        return clone(stopwatch);
      case "stopwatch_stop":
        stopwatch = { ...stopwatch, state: "paused", elapsedMs: stopwatch.elapsedMs + 2_000 };
        return clone(stopwatch);
      case "stopwatch_lap":
        stopwatch = { ...stopwatch, lapsMs: [...stopwatch.lapsMs, 1_000], currentLapMs: 0 };
        return clone(stopwatch);
      case "stopwatch_reset":
        stopwatch = { state: "idle", elapsedMs: 0, currentLapMs: 0, lapsMs: [] };
        return clone(stopwatch);

      case "backup_export":
        if (typeof args.path !== "string" || !args.path.trim()) {
          throw { code: "validation", category: "validation", message: "Informe o caminho do backup." };
        }
        return { path: args.path, summary: backupSummary() };
      case "backup_preview":
        return backupSummary();
      case "backup_import": {
        const now = isoNow();
        const importedAlarm = makeAlarm("Importado", "06:30", { type: "weekly", days: [1, 3, 5] }, {
          id: uuid(),
          createdAt: now,
          updatedAt: now,
        });
        alarms = [importedAlarm];
        const summary = backupSummary();
        emit("scheduler://reconciled", { scheduled: 1, cancelled: 0, due: 0, failures: [] });
        return {
          path: args.path,
          summary,
          scheduler: { now, scheduled: 1, cancelled: 0, due: 0, failures: [] },
        };
      }
      case "window_hide":
        return null;
      default:
        throw {
          code: "not_found",
          category: "not_found",
          message: `Comando mock não implementado: ${command}`,
        };
    }
  };

  const internals = {
    invoke: invokeMock,
    transformCallback: (callback: (event: unknown) => void, once = false) => {
      const id = nextCallbackId++;
      const wrapped = (event: unknown) => {
        if (once) callbacks.delete(id);
        callback(event);
      };
      callbacks.set(id, wrapped);
      (window as unknown as Record<string, unknown>)[`_${id}`] = wrapped;
      return id;
    },
    unregisterCallback: (id: number) => {
      callbacks.delete(id);
    },
  };

  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = internals;
  (window as unknown as Record<string, unknown>).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: () => undefined,
  };

  window.__KLOK_E2E__ = {
    emit,
    calls: () => clone(calls),
    state: () =>
      clone({ settings, alarms, media, playlists, timers, stopwatch, audio, platform, active }),
    setNextOpen: (value) => {
      nextOpen = value;
    },
    setNextSave: (value) => {
      nextSave = value;
    },
    failNext: (command, message) => {
      failures.set(command, message);
    },
    pushActiveAlarm: () => {
      const alarm = alarms[0];
      const entry = activeAlarmEntry(alarm);
      active = [entry];
      audio.activeAlarm = {
        occurrenceId: (entry.occurrence as { id: string }).id,
        source: alarm.soundId,
        volume: alarm.volume,
        fadeInMs: alarm.fadeInMs,
        usingFallback: false,
        fallbackReason: null,
      };
      emit("alarm://ringing", (entry.occurrence as { id: string }).id);
    },
    completeTimer: (timerId) => {
      const timer = timers.find((item) => item.id === timerId);
      if (!timer) throw new Error(`Timer inexistente: ${timerId}`);
      timer.state = "completed";
      timer.remainingMs = 0;
      timer.startedAtUtc = null;
      timer.updatedAt = isoNow();
      audio.activeAlarm = {
        occurrenceId: `timer-${timerId}`,
        source: null,
        volume: 1,
        fadeInMs: 0,
        usingFallback: true,
        fallbackReason: "missing_source",
      };
      emit("timer://completed", { timerId, audio: clone(audio) });
    },
    listenerCount: (event) => listeners.get(event)?.size ?? 0,
  };
}
