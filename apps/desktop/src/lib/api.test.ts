import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
  openDialog: vi.fn(),
  saveDialog: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: mocks.openDialog,
  save: mocks.saveDialog,
}));

import {
  createTimer,
  errorMessage,
  exportBackup,
  importBackup,
  importMedia,
  listMedia,
  onAlarmRinging,
  onTimerCompleted,
  pickAudioFiles,
  pickBackupFile,
  pickBackupSavePath,
  pickDirectory,
  previewBackup,
  saveAlarm,
  setSetting,
  settingsBool,
  settingsNumber,
  type AlarmInput,
} from "./api";

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(null);
  mocks.listen.mockReset().mockResolvedValue(() => undefined);
  mocks.openDialog.mockReset().mockResolvedValue(null);
  mocks.saveDialog.mockReset().mockResolvedValue(null);
});

describe("API wrappers", () => {
  it("invokes alarm save with camelCase payload", async () => {
    const input: AlarmInput = {
      id: null,
      title: "Acordar",
      enabled: true,
      localTime: "07:00",
      timezoneId: "America/Sao_Paulo",
      recurrence: { type: "weekly", days: [1, 2, 3, 4, 5] },
      soundId: null,
      volume: 0.75,
      fadeInMs: 0,
      snoozeMinutes: 9,
    };

    await saveAlarm(input);

    expect(mocks.invoke).toHaveBeenCalledWith("alarm_save", { input });
  });

  it("normalizes optional query and import arguments", async () => {
    await listMedia();
    expect(mocks.invoke).toHaveBeenCalledWith("media_list", { query: null });

    await listMedia("jazz");
    expect(mocks.invoke).toHaveBeenCalledWith("media_list", { query: "jazz" });

    await importMedia(["/music"], true);
    expect(mocks.invoke).toHaveBeenCalledWith("media_import", {
      paths: ["/music"],
      followSymlinks: true,
    });
  });

  it("forwards timer and settings commands", async () => {
    await createTimer(60_000);
    expect(mocks.invoke).toHaveBeenCalledWith("timer_create", { durationMs: 60_000 });

    await setSetting("clock.use24Hour", false);
    expect(mocks.invoke).toHaveBeenCalledWith("settings_set", {
      key: "clock.use24Hour",
      value: false,
    });
  });

  it("subscribes to backend events and returns unlisten", async () => {
    const unlisten = vi.fn();
    mocks.listen.mockResolvedValue(unlisten);
    const handler = vi.fn();

    const stopRinging = await onAlarmRinging(handler);
    expect(mocks.listen).toHaveBeenCalledWith("alarm://ringing", expect.any(Function));
    const ringingCallback = mocks.listen.mock.calls[0]?.[1] as (event: {
      payload: unknown;
    }) => void;
    ringingCallback({ payload: "occ-1" });
    expect(handler).toHaveBeenCalledWith("occ-1");
    stopRinging();
    expect(unlisten).toHaveBeenCalled();

    const timerHandler = vi.fn();
    await onTimerCompleted(timerHandler);
    expect(mocks.listen).toHaveBeenLastCalledWith("timer://completed", expect.any(Function));
  });

  it("opens native dialogs with audio filters", async () => {
    mocks.openDialog.mockResolvedValueOnce(["/a.mp3", "/b.flac"]);
    await expect(pickAudioFiles()).resolves.toEqual(["/a.mp3", "/b.flac"]);
    expect(mocks.openDialog).toHaveBeenCalledWith(
      expect.objectContaining({
        multiple: true,
        directory: false,
        filters: [{ name: "Áudio", extensions: ["wav", "mp3", "flac", "ogg"] }],
      }),
    );

    mocks.openDialog.mockResolvedValueOnce(null);
    await expect(pickAudioFiles()).resolves.toEqual([]);

    mocks.openDialog.mockResolvedValueOnce("/music");
    await expect(pickDirectory()).resolves.toBe("/music");
    mocks.openDialog.mockResolvedValueOnce(["/not-a-directory"]);
    await expect(pickDirectory()).resolves.toBeNull();
  });

  it("forwards backup commands and backup dialogs", async () => {
    await exportBackup("/tmp/klok.json");
    expect(mocks.invoke).toHaveBeenCalledWith("backup_export", { path: "/tmp/klok.json" });

    await previewBackup("/tmp/klok.json");
    expect(mocks.invoke).toHaveBeenCalledWith("backup_preview", { path: "/tmp/klok.json" });

    await importBackup("/tmp/klok.json");
    expect(mocks.invoke).toHaveBeenCalledWith("backup_import", { path: "/tmp/klok.json" });

    mocks.saveDialog.mockResolvedValueOnce("/tmp/export.json");
    await expect(pickBackupSavePath()).resolves.toBe("/tmp/export.json");
    expect(mocks.saveDialog).toHaveBeenCalledWith(
      expect.objectContaining({
        defaultPath: expect.stringMatching(/^klok-backup-\d{4}-\d{2}-\d{2}\.json$/),
        filters: [{ name: "Backup do Klok", extensions: ["json"] }],
      }),
    );
    mocks.saveDialog.mockResolvedValueOnce(null);
    await expect(pickBackupSavePath()).resolves.toBeNull();

    mocks.openDialog.mockResolvedValueOnce("/tmp/import.json");
    await expect(pickBackupFile()).resolves.toBe("/tmp/import.json");
    expect(mocks.openDialog).toHaveBeenCalledWith(
      expect.objectContaining({
        multiple: false,
        directory: false,
        filters: [{ name: "Backup do Klok", extensions: ["json"] }],
      }),
    );
  });

  it("reads setting values with safe fallbacks", () => {
    const settings = {
      "clock.use24Hour": false,
      "audio.masterVolume": 0.5,
      "timer.maxActive": "invalid",
    };
    expect(settingsBool(settings, "clock.use24Hour", true)).toBe(false);
    expect(settingsBool(settings, "missing", true)).toBe(true);
    expect(settingsNumber(settings, "audio.masterVolume", 1)).toBe(0.5);
    expect(settingsNumber(settings, "timer.maxActive", 5)).toBe(5);
    expect(settingsNumber(settings, "missing", 5)).toBe(5);
  });

  it("extracts human readable error messages", () => {
    expect(errorMessage("falha direta")).toBe("falha direta");
    expect(errorMessage({ code: "x", category: "validation", message: "inválido" })).toBe(
      "inválido",
    );
    expect(errorMessage(new Error("quebrou"))).toBe("quebrou");
    expect(errorMessage({})).toBe("Ocorreu um erro inesperado.");
  });
});
