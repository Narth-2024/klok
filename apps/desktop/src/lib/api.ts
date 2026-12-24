import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";

export interface ApiError {
  code: string;
  category: string;
  message: string;
}

export interface ClockDto {
  utcIso: string;
  localIso: string;
  localDate: string;
  localTime: string;
  weekdayIso: number;
  timezoneId: string;
  utcOffsetSeconds: number;
  unixTimestampMs: number;
}

export type RecurrenceDto =
  | { type: "once"; date: string }
  | { type: "weekly"; days: number[] };

export interface OccurrenceDto {
  id: string;
  alarmId: string;
  scheduledAtUtc: string;
  triggerAtUtc: string;
  localDatetime: string;
  timezoneId: string;
  status: string;
  firedAt: string | null;
  dismissedAt: string | null;
  snoozedUntilUtc: string | null;
}

export interface AlarmDto {
  id: string;
  title: string;
  enabled: boolean;
  localTime: string;
  timezoneId: string;
  recurrence: RecurrenceDto;
  soundId: string | null;
  volume: number;
  fadeInMs: number;
  snoozeMinutes: number;
  createdAt: string;
  updatedAt: string;
  nextOccurrence: OccurrenceDto | null;
}

export interface AlarmInput {
  id: string | null;
  title: string;
  enabled: boolean;
  localTime: string;
  timezoneId: string;
  recurrence: RecurrenceDto;
  soundId: string | null;
  volume: number;
  fadeInMs: number;
  snoozeMinutes: number;
}

export interface ActiveAlarmDto {
  occurrence: OccurrenceDto;
  alarm: AlarmDto;
  snoozeMinutes: number;
  volume: number;
  fadeInMs: number;
}

export interface PreviewStateDto {
  path: string;
  volume: number;
  fadeInMs: number;
}

export interface ActiveAudioAlarmDto {
  occurrenceId: string;
  source: string | null;
  volume: number;
  fadeInMs: number;
  usingFallback: boolean;
  fallbackReason: "missing_source" | "invalid_source" | null;
}

export interface AudioStateDto {
  preview: PreviewStateDto | null;
  activeAlarm: ActiveAudioAlarmDto | null;
  queuedAlarms: string[];
  masterVolume: number;
}

export interface AudioDeviceDto {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface MediaDto {
  id: string;
  path: string;
  canonicalPath: string;
  title: string | null;
  artist: string | null;
  album: string | null;
  durationMs: number | null;
  format: string | null;
  availability: "available" | "missing" | "unreadable";
  fileSizeBytes: number | null;
  modifiedAtUtc: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface ScanProgressDto {
  jobId: string;
  phase: "discovering" | "probing" | "completed";
  rootsTotal: number;
  rootsCompleted: number;
  totalFiles: number | null;
  processedFiles: number;
  imported: number;
  updated: number;
  skipped: number;
  failed: number;
  currentPath: string | null;
}

export interface ScanSummaryDto {
  jobId: string;
  rootsScanned: number;
  discovered: number;
  imported: number;
  updated: number;
  skipped: number;
  failed: number;
  markedMissing: number;
  startedAt: string;
  finishedAt: string;
}

export interface AvailabilityReportDto {
  checked: number;
  available: number;
  missing: number;
  unreadable: number;
  changed: number;
}

export interface PlaylistDto {
  id: string;
  name: string;
  items: string[];
  createdAt: string;
  updatedAt: string;
}

export interface TimerDto {
  id: string;
  durationMs: number;
  state: "idle" | "running" | "paused" | "completed" | "cancelled";
  remainingMs: number;
  startedAtUtc: string | null;
  pausedAtUtc: string | null;
  updatedAt: string;
}

export interface StopwatchDto {
  state: "idle" | "running" | "paused";
  elapsedMs: number;
  currentLapMs: number;
  lapsMs: number[];
}

export type SettingsMap = Record<string, unknown>;

export interface AutostartDto {
  supported: boolean;
  enabled: boolean;
  path: string | null;
  detail: string;
}

export interface SchedulerDto {
  backend: string;
  native: boolean;
  survivesProcessExit: boolean;
  wakeFromSuspend: boolean;
  detail: string;
}

export interface PlatformStatusDto {
  os: string;
  arch: string;
  sessionType: string;
  systemdUserAvailable: boolean;
  autostart: AutostartDto;
  traySupported: boolean;
  notificationsSupported: boolean;
  notificationsDetail: string;
  notes: string[];
  scheduler: SchedulerDto;
  dataDir: string;
  databasePath: string;
  appVersion: string;
}

export interface SchedulerReportDto {
  now: string | null;
  scheduled: number;
  cancelled: number;
  due: number;
  failures: string[];
}

export interface TimerCompletedPayload {
  timerId: string;
  audio: AudioStateDto;
}

export interface BackupSummaryDto {
  exportedAt: string;
  appVersion: string;
  alarms: number;
  media: number;
  playlists: number;
  settings: number;
}

export interface BackupExportDto {
  path: string;
  summary: BackupSummaryDto;
}

export interface BackupImportDto {
  path: string;
  summary: BackupSummaryDto;
  scheduler: SchedulerReportDto;
}

export const DEFAULT_SETTINGS: SettingsMap = {
  "clock.showSeconds": true,
  "clock.showDate": true,
  "clock.use24Hour": true,
  "audio.masterVolume": 1.0,
  "audio.previewVolume": 0.7,
  "behavior.closeToTray": false,
  "behavior.notifications": true,
  "timer.maxActive": 5,
};

export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.trim()) return message;
  }
  if (error instanceof Error) return error.message;
  return "Ocorreu um erro inesperado.";
}

// Clock
export const getClock = () => invoke<ClockDto>("clock_get_current");

// Alarms
export const listAlarms = () => invoke<AlarmDto[]>("alarms_list");
export const saveAlarm = (input: AlarmInput) => invoke<AlarmDto>("alarm_save", { input });
export const deleteAlarm = (id: string) => invoke<boolean>("alarm_delete", { id });
export const setAlarmEnabled = (id: string, enabled: boolean) =>
  invoke<AlarmDto>("alarm_set_enabled", { id, enabled });
export const listActiveAlarms = () => invoke<ActiveAlarmDto[]>("alarms_active");
export const dismissAlarm = (occurrenceId: string) =>
  invoke<boolean>("alarm_dismiss", { occurrenceId });
export const snoozeAlarm = (occurrenceId: string, minutes?: number) =>
  invoke<boolean>("alarm_snooze", { occurrenceId, minutes: minutes ?? null });
export const testAlarmSound = (alarmId: string) =>
  invoke<AudioStateDto>("alarm_test_sound", { alarmId });
export const stopTestAlarmSound = (alarmId: string) =>
  invoke<AudioStateDto>("alarm_stop_test_sound", { alarmId });

// Audio
export const getAudioState = () => invoke<AudioStateDto>("audio_get_state");
export const listAudioDevices = () => invoke<AudioDeviceDto[]>("audio_list_devices");
export const previewMedia = (mediaId: string, volume?: number) =>
  invoke<AudioStateDto>("audio_preview_media", { mediaId, volume: volume ?? null });
export const previewFile = (path: string, volume?: number) =>
  invoke<AudioStateDto>("audio_preview_file", { path, volume: volume ?? null });
export const stopPreview = () => invoke<AudioStateDto>("audio_stop_preview");
export const setMasterVolume = (volume: number) =>
  invoke<AudioStateDto>("audio_set_master_volume", { volume });
export const setAlarmVolume = (occurrenceId: string, volume: number) =>
  invoke<AudioStateDto>("audio_set_alarm_volume", { occurrenceId, volume });

// Media library
export const listMedia = (query?: string) =>
  invoke<MediaDto[]>("media_list", { query: query ?? null });
export const importMedia = (paths: string[], followSymlinks = false) =>
  invoke<ScanSummaryDto>("media_import", { paths, followSymlinks });
export const refreshMediaAvailability = () =>
  invoke<AvailabilityReportDto>("media_refresh_availability");
export const relinkMedia = (id: string, path: string) =>
  invoke<MediaDto>("media_relink", { id, path });
export const deleteMedia = (id: string) => invoke<boolean>("media_delete", { id });

// Playlists
export const listPlaylists = () => invoke<PlaylistDto[]>("playlists_list");
export const createPlaylist = (name: string) =>
  invoke<PlaylistDto>("playlist_create", { name });
export const renamePlaylist = (id: string, name: string) =>
  invoke<PlaylistDto>("playlist_rename", { id, name });
export const deletePlaylist = (id: string) => invoke<boolean>("playlist_delete", { id });
export const addPlaylistItem = (id: string, mediaId: string) =>
  invoke<PlaylistDto>("playlist_add_item", { id, mediaId });
export const removePlaylistItem = (id: string, mediaId: string) =>
  invoke<PlaylistDto>("playlist_remove_item", { id, mediaId });
export const reorderPlaylist = (id: string, itemIds: string[]) =>
  invoke<PlaylistDto>("playlist_reorder", { id, itemIds });

// Timers
export const listTimers = () => invoke<TimerDto[]>("timers_list");
export const createTimer = (durationMs: number) =>
  invoke<TimerDto>("timer_create", { durationMs });
export const startTimer = (id: string) => invoke<TimerDto>("timer_start", { id });
export const pauseTimer = (id: string) => invoke<TimerDto>("timer_pause", { id });
export const resumeTimer = (id: string) => invoke<TimerDto>("timer_resume", { id });
export const cancelTimer = (id: string) => invoke<TimerDto>("timer_cancel", { id });
export const restartTimer = (id: string) => invoke<TimerDto>("timer_restart", { id });
export const stopTimerAlert = (id: string) => invoke<TimerDto>("timer_stop_alert", { id });
export const deleteTimer = (id: string) => invoke<boolean>("timer_delete", { id });

// Stopwatch
export const getStopwatch = () => invoke<StopwatchDto>("stopwatch_get");
export const startStopwatch = () => invoke<StopwatchDto>("stopwatch_start");
export const stopStopwatch = () => invoke<StopwatchDto>("stopwatch_stop");
export const lapStopwatch = () => invoke<StopwatchDto>("stopwatch_lap");
export const resetStopwatch = () => invoke<StopwatchDto>("stopwatch_reset");

// Settings & platform
export const getSettings = () => invoke<SettingsMap>("settings_get_all");
export const setSetting = (key: string, value: unknown) =>
  invoke<SettingsMap>("settings_set", { key, value });
export const getPlatformStatus = () => invoke<PlatformStatusDto>("platform_get_status");
export const setAutostart = (enabled: boolean) =>
  invoke<PlatformStatusDto>("platform_set_autostart", { enabled });
export const reconcileScheduler = () => invoke<SchedulerReportDto>("scheduler_reconcile");
export const hideWindow = () => invoke<void>("window_hide");

// Backup / export / import
export const exportBackup = (path: string) =>
  invoke<BackupExportDto>("backup_export", { path });
export const previewBackup = (path: string) =>
  invoke<BackupSummaryDto>("backup_preview", { path });
export const importBackup = (path: string) =>
  invoke<BackupImportDto>("backup_import", { path });

// Events
export type AlarmEventPayload = string;

export function onScanProgress(handler: (payload: ScanProgressDto) => void): Promise<UnlistenFn> {
  return listen<ScanProgressDto>("media://scan-progress", (event) => handler(event.payload));
}

export function onAlarmRinging(handler: (occurrenceId: string) => void): Promise<UnlistenFn> {
  return listen<string>("alarm://ringing", (event) => handler(event.payload));
}

export function onAlarmError(handler: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>("alarm://error", (event) => handler(event.payload));
}

export function onSchedulerReconciled(
  handler: (payload: {
    scheduled: number;
    cancelled: number;
    due: number;
    failures: string[];
  }) => void,
): Promise<UnlistenFn> {
  return listen("scheduler://reconciled", (event) =>
    handler(event.payload as { scheduled: number; cancelled: number; due: number; failures: string[] }),
  );
}

export function onTimerCompleted(handler: (payload: TimerCompletedPayload) => void): Promise<UnlistenFn> {
  return listen<TimerCompletedPayload>("timer://completed", (event) => handler(event.payload));
}

// Native dialogs (these commands require the Tauri dialog plugin capability).
export async function pickAudioFiles(): Promise<string[]> {
  const selected = await openDialog({
    title: "Adicionar arquivos de áudio",
    multiple: true,
    directory: false,
    filters: [{ name: "Áudio", extensions: ["wav", "mp3", "flac", "ogg"] }],
  });
  if (!selected) return [];
  return Array.isArray(selected) ? selected : [selected];
}

export async function pickDirectory(): Promise<string | null> {
  const selected = await openDialog({
    title: "Adicionar pasta de áudio",
    multiple: false,
    directory: true,
    recursive: true,
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickAudioFile(title = "Selecionar arquivo de áudio"): Promise<string | null> {
  const selected = await openDialog({
    title,
    multiple: false,
    directory: false,
    filters: [{ name: "Áudio", extensions: ["wav", "mp3", "flac", "ogg"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickBackupSavePath(): Promise<string | null> {
  const today = new Date().toISOString().slice(0, 10);
  const selected = await saveDialog({
    title: "Exportar backup do Klok",
    defaultPath: `klok-backup-${today}.json`,
    filters: [{ name: "Backup do Klok", extensions: ["json"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickBackupFile(): Promise<string | null> {
  const selected = await openDialog({
    title: "Selecionar backup do Klok",
    multiple: false,
    directory: false,
    filters: [{ name: "Backup do Klok", extensions: ["json"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export function settingsBool(settings: SettingsMap, key: string, fallback: boolean): boolean {
  const value = settings[key];
  return typeof value === "boolean" ? value : fallback;
}

export function settingsNumber(settings: SettingsMap, key: string, fallback: number): number {
  const value = settings[key];
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}
