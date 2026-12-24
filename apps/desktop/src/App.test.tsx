import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type {
  ActiveAlarmDto,
  AlarmDto,
  AudioStateDto,
  ClockDto,
  PlatformStatusDto,
  SettingsMap,
  TimerDto,
} from "./lib/api";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  openDialog: vi.fn(),
  saveDialog: vi.fn(),
  listeners: new Map<string, Set<(event: { payload: unknown }) => void>>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (event: string, handler: (event: { payload: unknown }) => void) => {
      let handlers = mocks.listeners.get(event);
      if (!handlers) {
        handlers = new Set();
        mocks.listeners.set(event, handlers);
      }
      handlers.add(handler);
      return () => {
        handlers?.delete(handler);
      };
    },
  ),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: mocks.openDialog,
  save: mocks.saveDialog,
}));

import { App } from "./App";

const SETTINGS: SettingsMap = {
  "clock.showSeconds": true,
  "clock.showDate": true,
  "clock.use24Hour": true,
  "audio.masterVolume": 1.0,
  "audio.previewVolume": 0.7,
  "behavior.closeToTray": false,
  "behavior.notifications": true,
  "timer.maxActive": 5,
};

const CLOCK: ClockDto = {
  utcIso: "2026-12-23T12:00:00.000Z",
  localIso: "2026-12-23T09:00:00-03:00",
  localDate: "2026-12-23",
  localTime: "09:00:00",
  weekdayIso: 3,
  timezoneId: "America/Sao_Paulo",
  utcOffsetSeconds: -10800,
  unixTimestampMs: 1798027200000,
};

const ALARM: AlarmDto = {
  id: "11111111-1111-4111-8111-111111111111",
  title: "Acordar",
  enabled: true,
  localTime: "07:00",
  timezoneId: "America/Sao_Paulo",
  recurrence: { type: "weekly", days: [1, 2, 3, 4, 5] },
  soundId: null,
  volume: 0.75,
  fadeInMs: 0,
  snoozeMinutes: 9,
  createdAt: "2026-12-20T10:00:00.000Z",
  updatedAt: "2026-12-20T10:00:00.000Z",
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
};

const AUDIO_STATE: AudioStateDto = {
  preview: null,
  activeAlarm: null,
  queuedAlarms: [],
  masterVolume: 1.0,
};

const PLATFORM: PlatformStatusDto = {
  os: "linux",
  arch: "x86_64",
  sessionType: "wayland",
  systemdUserAvailable: true,
  autostart: {
    supported: true,
    enabled: false,
    path: "/home/nathan/.config/autostart/com.klok.desktop.desktop",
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
  dataDir: "/home/nathan/.local/share/com.klok.desktop",
  databasePath: "/home/nathan/.local/share/com.klok.desktop/klok.sqlite3",
  appVersion: "0.1.0",
};

function activeAlarm(): ActiveAlarmDto {
  return {
    occurrence: ALARM.nextOccurrence!,
    alarm: ALARM,
    snoozeMinutes: 9,
    volume: 0.75,
    fadeInMs: 0,
  };
}

function installBackend(options: { withActiveAlarm?: boolean } = {}) {
  let active: ActiveAlarmDto[] = options.withActiveAlarm ? [activeAlarm()] : [];
  let alarms: AlarmDto[] = [ALARM];
  let settings: SettingsMap = { ...SETTINGS };
  let timers: TimerDto[] = [
    {
      id: "33333333-3333-4333-8333-333333333333",
      durationMs: 60_000,
      state: "completed",
      remainingMs: 0,
      startedAtUtc: null,
      pausedAtUtc: null,
      updatedAt: "2026-12-23T12:01:00.000Z",
    },
  ];

  mocks.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "settings_get_all":
        return settings;
      case "settings_set": {
        settings = { ...settings, [String(args?.key)]: args?.value };
        return settings;
      }
      case "platform_get_status":
        return PLATFORM;
      case "platform_set_autostart":
        return {
          ...PLATFORM,
          autostart: { ...PLATFORM.autostart, enabled: Boolean(args?.enabled) },
        };
      case "audio_get_state":
        return AUDIO_STATE;
      case "audio_list_devices":
        return [{ id: "default", name: "Alto-falantes internos", isDefault: true }];
      case "alarms_list":
        return alarms;
      case "alarm_delete": {
        const id = String(args?.id ?? "");
        alarms = alarms.filter((alarm) => alarm.id !== id);
        return true;
      }
      case "alarms_active":
        return active;
      case "alarm_dismiss":
      case "alarm_snooze":
        active = active.filter(
          (item) => item.occurrence.id !== (args?.occurrenceId as string),
        );
        return true;
      case "alarm_set_enabled":
        return { ...ALARM, enabled: Boolean(args?.enabled) };
      case "media_list":
        return [];
      case "playlists_list":
        return [];
      case "clock_get_current":
        return CLOCK;
      case "timers_list":
        return timers.map((timer) => ({ ...timer }));
      case "timer_stop_alert": {
        const timer = timers.find((item) => item.id === args?.id);
        if (!timer) {
          throw { code: "not_found", category: "not_found", message: "timer não encontrado" };
        }
        if (timer.state === "completed") timer.state = "cancelled";
        return { ...timer };
      }
      case "timer_delete": {
        const id = String(args?.id ?? "");
        timers = timers.filter((timer) => timer.id !== id);
        return true;
      }
      case "stopwatch_get":
        return { state: "idle", elapsedMs: 0, currentLapMs: 0, lapsMs: [] };
      case "scheduler_reconcile":
        return { now: null, scheduled: 2, cancelled: 0, due: 0, failures: [] };
      default:
        return null;
    }
  });
}

async function renderBooted(options: { withActiveAlarm?: boolean } = {}) {
  installBackend(options);
  const result = render(<App />);
  await screen.findByTestId("clock-time");
  return result;
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.openDialog.mockReset().mockResolvedValue(null);
  mocks.saveDialog.mockReset().mockResolvedValue(null);
  mocks.listeners.clear();
});

describe("App shell", () => {
  it("loads the clock dashboard and navigates across all sections", async () => {
    await renderBooted();

    expect(screen.getByTestId("clock-date")).toBeInTheDocument();
    expect(screen.getAllByText(/America\/Sao_Paulo/).length).toBeGreaterThan(0);
    expect(screen.getByText("Acordar")).toBeInTheDocument();
    expect(screen.getByText("Scheduler nativo (systemd --user)")).toBeInTheDocument();

    const nav = screen.getByRole("navigation", { name: "Seções do Klok" });

    fireEvent.click(within(nav).getByRole("button", { name: "Alarmes" }));
    expect(
      await screen.findByRole("heading", { name: "Horários que respeitam sua rotina" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Acordar" })).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "Timer" }));
    expect(
      await screen.findByRole("heading", { name: "Contagens regressivas sob controle" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("Parar alerta")).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "Cronômetro" }));
    expect(
      await screen.findByRole("heading", { name: "Meça voltas com precisão monotônica" }),
    ).toBeInTheDocument();
    expect(await screen.findByTestId("stopwatch-time")).toHaveTextContent("00:00.00");

    fireEvent.click(within(nav).getByRole("button", { name: "Biblioteca" }));
    expect(
      await screen.findByRole("heading", { name: "Seus sons, somente no seu computador" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("Sua biblioteca está vazia")).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "Ajustes" }));
    expect(
      await screen.findByRole("heading", { name: "Preferências e plataforma" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("linux · x86_64")).toBeInTheDocument();
    expect(screen.getByText("Alto-falantes internos")).toBeInTheDocument();
  });

  it("opens the alarm editor from the clock quick action", async () => {
    await renderBooted();

    fireEvent.click(screen.getByRole("button", { name: "Novo alarme" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo alarme" });
    expect(within(dialog).getByLabelText("Horário")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Salvar alarme" })).toBeInTheDocument();

    fireEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("requires confirmation before deleting an alarm", async () => {
    await renderBooted();
    const nav = screen.getByRole("navigation", { name: "Seções do Klok" });
    fireEvent.click(within(nav).getByRole("button", { name: "Alarmes" }));

    fireEvent.click(await screen.findByRole("button", { name: "Excluir alarme" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Excluir alarme" });
    expect(within(confirm).getByText(/Acordar/)).toBeInTheDocument();
    expect(mocks.invoke).not.toHaveBeenCalledWith("alarm_delete", { id: ALARM.id });

    fireEvent.click(within(confirm).getByRole("button", { name: "Cancelar" }));
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog", { name: "Excluir alarme" })).not.toBeInTheDocument(),
    );
    expect(screen.getByRole("heading", { name: "Acordar" })).toBeInTheDocument();
    expect(mocks.invoke).not.toHaveBeenCalledWith("alarm_delete", { id: ALARM.id });

    fireEvent.click(screen.getByRole("button", { name: "Excluir alarme" }));
    const confirmAgain = await screen.findByRole("alertdialog", { name: "Excluir alarme" });
    fireEvent.click(within(confirmAgain).getByRole("button", { name: "Excluir alarme" }));

    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("alarm_delete", { id: ALARM.id }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog", { name: "Excluir alarme" })).not.toBeInTheDocument(),
    );
    await waitFor(() =>
      expect(screen.queryByRole("heading", { name: "Acordar" })).not.toBeInTheDocument(),
    );
  });

  it("shows the active alarm overlay and dismisses it", async () => {
    await renderBooted({ withActiveAlarm: true });

    const overlay = await screen.findByRole("alertdialog", { name: "Alarme tocando" });
    expect(within(overlay).getByTestId("ringing-time")).toHaveTextContent("07:00");
    expect(within(overlay).getByText("Acordar")).toBeInTheDocument();

    fireEvent.click(within(overlay).getByRole("button", { name: "Desligar" }));

    await waitFor(() =>
      expect(screen.queryByRole("alertdialog", { name: "Alarme tocando" })).not.toBeInTheDocument(),
    );
    expect(mocks.invoke).toHaveBeenCalledWith("alarm_dismiss", {
      occurrenceId: ALARM.nextOccurrence!.id,
    });
  });

  it("shows snooze error feedback without closing the overlay", async () => {
    await renderBooted({ withActiveAlarm: true });
    const overlay = await screen.findByRole("alertdialog", { name: "Alarme tocando" });

    const original = mocks.invoke.getMockImplementation();
    mocks.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === "alarm_snooze") {
        throw { code: "snooze", category: "validation", message: "soneca indisponível" };
      }
      return original?.(command, args);
    });

    fireEvent.click(within(overlay).getByRole("button", { name: /Soneca 9 min/ }));

    expect(await within(overlay).findByText("soneca indisponível")).toBeInTheDocument();
    expect(screen.getByRole("alertdialog", { name: "Alarme tocando" })).toBeInTheDocument();
  });

  it("saves settings toggles through the backend", async () => {
    await renderBooted();
    const nav = screen.getByRole("navigation", { name: "Seções do Klok" });
    fireEvent.click(within(nav).getByRole("button", { name: "Ajustes" }));

    const toggle = await screen.findByRole("switch", { name: /Exibir segundos/ });
    expect(toggle).toBeChecked();
    fireEvent.click(toggle);

    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("settings_set", {
        key: "clock.showSeconds",
        value: false,
      }),
    );
    await waitFor(() =>
      expect(screen.getByRole("switch", { name: /Exibir segundos/ })).not.toBeChecked(),
    );
  });

  it("shows timer completion banners and stops the alert", async () => {
    await renderBooted();

    await waitFor(() =>
      expect(mocks.listeners.get("timer://completed")?.size ?? 0).toBeGreaterThan(0),
    );

    act(() => {
      for (const handler of mocks.listeners.get("timer://completed") ?? []) {
        handler({
          payload: {
            timerId: "33333333-3333-4333-8333-333333333333",
            audio: AUDIO_STATE,
          },
        });
      }
    });

    expect(await screen.findByText("Timer concluído.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Parar alerta" }));

    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("timer_stop_alert", {
        id: "33333333-3333-4333-8333-333333333333",
      }),
    );
    await waitFor(() => expect(screen.queryByText("Timer concluído.")).not.toBeInTheDocument());
  });

  it("clears the completion banner when stopping the alert from the timer page", async () => {
    await renderBooted();
    await waitFor(() =>
      expect(mocks.listeners.get("timer://completed")?.size ?? 0).toBeGreaterThan(0),
    );

    act(() => {
      for (const handler of mocks.listeners.get("timer://completed") ?? []) {
        handler({
          payload: {
            timerId: "33333333-3333-4333-8333-333333333333",
            audio: AUDIO_STATE,
          },
        });
      }
    });

    const nav = screen.getByRole("navigation", { name: "Seções do Klok" });
    fireEvent.click(within(nav).getByRole("button", { name: "Timer" }));

    const list = await screen.findByRole("list", { name: "Timers" });
    fireEvent.click(within(list).getByRole("button", { name: "Parar alerta" }));

    await waitFor(() =>
      expect(screen.queryByText("Timer concluído.")).not.toBeInTheDocument(),
    );
    expect(mocks.invoke).toHaveBeenCalledWith("timer_stop_alert", {
      id: "33333333-3333-4333-8333-333333333333",
    });
    expect(await within(list).findByText("Cancelado", { exact: true })).toBeInTheDocument();
  });

  it("clears the completion banner when deleting the timer from the timer page", async () => {
    await renderBooted();
    await waitFor(() =>
      expect(mocks.listeners.get("timer://completed")?.size ?? 0).toBeGreaterThan(0),
    );

    act(() => {
      for (const handler of mocks.listeners.get("timer://completed") ?? []) {
        handler({
          payload: {
            timerId: "33333333-3333-4333-8333-333333333333",
            audio: AUDIO_STATE,
          },
        });
      }
    });

    const nav = screen.getByRole("navigation", { name: "Seções do Klok" });
    fireEvent.click(within(nav).getByRole("button", { name: "Timer" }));

    const list = await screen.findByRole("list", { name: "Timers" });
    fireEvent.click(within(list).getByRole("button", { name: "Excluir timer" }));

    await waitFor(() =>
      expect(screen.queryByText("Timer concluído.")).not.toBeInTheDocument(),
    );
    expect(mocks.invoke).toHaveBeenCalledWith("timer_delete", {
      id: "33333333-3333-4333-8333-333333333333",
    });
    expect(await screen.findByText("Nenhum timer criado")).toBeInTheDocument();
  });

  it("exports and imports a backup from settings with confirmation", async () => {
    await renderBooted();
    const nav = screen.getByRole("navigation", { name: "Seções do Klok" });
    fireEvent.click(within(nav).getByRole("button", { name: "Ajustes" }));

    const summary = {
      exportedAt: "2026-12-23T12:00:00.000Z",
      appVersion: "1.0.0",
      alarms: 1,
      media: 0,
      playlists: 0,
      settings: 8,
    };
    const original = mocks.invoke.getMockImplementation();
    mocks.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      switch (command) {
        case "backup_export":
          return { path: args?.path, summary };
        case "backup_preview":
          return summary;
        case "backup_import":
          return {
            path: args?.path,
            summary,
            scheduler: { now: null, scheduled: 1, cancelled: 0, due: 0, failures: [] },
          };
        default:
          return original?.(command, args);
      }
    });

    mocks.saveDialog.mockResolvedValueOnce("/tmp/klok-backup.json");
    fireEvent.click(await screen.findByRole("button", { name: "Exportar backup…" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("backup_export", { path: "/tmp/klok-backup.json" }),
    );
    expect(await screen.findByText(/Backup exportado em \/tmp\/klok-backup\.json/)).toBeInTheDocument();

    mocks.openDialog.mockResolvedValueOnce("/tmp/import.json");
    fireEvent.click(screen.getByRole("button", { name: "Importar backup…" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Confirmar importação" });
    expect(within(confirm).getByText(/substituirá todos os/)).toBeInTheDocument();
    expect(mocks.invoke).not.toHaveBeenCalledWith("backup_import", { path: "/tmp/import.json" });

    fireEvent.click(within(confirm).getByRole("button", { name: "Confirmar importação" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("backup_import", { path: "/tmp/import.json" }),
    );
    expect(await screen.findByText(/Backup importado:/)).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog", { name: "Confirmar importação" })).not.toBeInTheDocument();
  });

  it("cancels backup import without importing", async () => {
    await renderBooted();
    const nav = screen.getByRole("navigation", { name: "Seções do Klok" });
    fireEvent.click(within(nav).getByRole("button", { name: "Ajustes" }));

    const original = mocks.invoke.getMockImplementation();
    mocks.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === "backup_preview") {
        return {
          exportedAt: "2026-12-23T12:00:00.000Z",
          appVersion: "1.0.0",
          alarms: 2,
          media: 1,
          playlists: 1,
          settings: 3,
        };
      }
      return original?.(command, args);
    });

    mocks.openDialog.mockResolvedValueOnce("/tmp/import.json");
    fireEvent.click(await screen.findByRole("button", { name: "Importar backup…" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Confirmar importação" });
    fireEvent.click(within(confirm).getByRole("button", { name: "Cancelar" }));
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog", { name: "Confirmar importação" })).not.toBeInTheDocument(),
    );
    expect(mocks.invoke).not.toHaveBeenCalledWith("backup_import", expect.anything());
  });

  it("surfaces backend alarm errors as a dismissible toast", async () => {
    await renderBooted();
    await waitFor(() => expect(mocks.listeners.get("alarm://error")?.size ?? 0).toBeGreaterThan(0));

    act(() => {
      for (const handler of mocks.listeners.get("alarm://error") ?? []) {
        handler({ payload: "saída de áudio indisponível" });
      }
    });

    expect(await screen.findByText("saída de áudio indisponível")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Fechar mensagem de erro" }));
    await waitFor(() =>
      expect(screen.queryByText("saída de áudio indisponível")).not.toBeInTheDocument(),
    );
  });
});
