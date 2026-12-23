import type { RecurrenceDto } from "./api";

export const WEEKDAYS: { iso: number; short: string; long: string }[] = [
  { iso: 1, short: "Seg", long: "Segunda" },
  { iso: 2, short: "Ter", long: "Terça" },
  { iso: 3, short: "Qua", long: "Quarta" },
  { iso: 4, short: "Qui", long: "Quinta" },
  { iso: 5, short: "Sex", long: "Sexta" },
  { iso: 6, short: "Sáb", long: "Sábado" },
  { iso: 7, short: "Dom", long: "Domingo" },
];

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

export function formatDuration(ms: number, withCentiseconds = false): string {
  const safe = Math.max(0, Math.floor(ms));
  const totalSeconds = Math.floor(safe / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const base =
    hours > 0
      ? `${pad2(hours)}:${pad2(minutes)}:${pad2(seconds)}`
      : `${pad2(minutes)}:${pad2(seconds)}`;
  if (!withCentiseconds) return base;
  const centiseconds = Math.floor((safe % 1000) / 10);
  return `${base}.${pad2(centiseconds)}`;
}

export function formatDurationWords(ms: number): string {
  const totalSeconds = Math.max(0, Math.round(ms / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const parts: string[] = [];
  if (hours > 0) parts.push(`${hours} h`);
  if (minutes > 0) parts.push(`${minutes} min`);
  if (seconds > 0 || parts.length === 0) parts.push(`${seconds} s`);
  return parts.join(" ");
}

export function formatMediaDuration(ms: number | null): string {
  if (ms === null) return "—";
  const total = Math.round(ms / 1000);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  return hours > 0
    ? `${hours}:${pad2(minutes)}:${pad2(seconds)}`
    : `${minutes}:${pad2(seconds)}`;
}

export function formatDateTime(iso: string | null | undefined, locale = "pt-BR"): string {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return new Intl.DateTimeFormat(locale, {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function formatOccurrenceDate(iso: string | null | undefined, locale = "pt-BR"): string {
  if (!iso) return "Sem próxima ocorrência";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Data inválida";
  return new Intl.DateTimeFormat(locale, {
    weekday: "short",
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function formatClockLabel(localTime: string): string {
  const [hourText, minuteText] = localTime.split(":");
  if (hourText === undefined || minuteText === undefined) return localTime;
  return `${hourText.padStart(2, "0")}:${minuteText.padStart(2, "0")}`;
}

export function recurrenceLabel(recurrence: RecurrenceDto): string {
  if (recurrence.type === "once") {
    const [year, month, day] = recurrence.date.split("-");
    return `Uma vez · ${day ?? ""}/${month ?? ""}/${year ?? ""}`;
  }
  const days = [...new Set(recurrence.days)].sort((a, b) => a - b);
  const workdays = [1, 2, 3, 4, 5];
  const weekend = [6, 7];
  const same = (a: number[], b: number[]) =>
    a.length === b.length && a.every((value, index) => value === b[index]);
  if (same(days, [1, 2, 3, 4, 5, 6, 7])) return "Todos os dias";
  if (same(days, workdays)) return "Dias úteis (Seg–Sex)";
  if (same(days, weekend)) return "Fins de semana";
  if (same(days, [1, 6, 7])) return "Seg, Sáb e Dom";
  return days
    .map((day) => WEEKDAYS.find((weekday) => weekday.iso === day)?.short ?? "?")
    .join(", ");
}

export function timeUntil(iso: string | null | undefined, now: Date): string {
  if (!iso) return "";
  const target = new Date(iso).getTime();
  if (Number.isNaN(target)) return "";
  const diff = target - now.getTime();
  if (diff <= 0) return "agora";
  const totalMinutes = Math.floor(diff / 60_000);
  if (totalMinutes < 1) return "em menos de 1 min";
  if (totalMinutes < 60) return `em ${totalMinutes} min`;
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours < 24) return minutes > 0 ? `em ${hours} h ${minutes} min` : `em ${hours} h`;
  const days = Math.floor(hours / 24);
  return `em ${days} d ${hours % 24} h`;
}

export function availabilityLabel(availability: string): string {
  switch (availability) {
    case "available":
      return "Disponível";
    case "missing":
      return "Ausente";
    case "unreadable":
      return "Sem permissão";
    default:
      return availability;
  }
}

export function whereLabel(where: string | null | undefined): string {
  if (!where) return "—";
  const normalized = where.replaceAll("\\", "/");
  const parts = normalized.split("/").filter(Boolean);
  return parts.length <= 2 ? normalized : `…/${parts.slice(-2).join("/")}`;
}
