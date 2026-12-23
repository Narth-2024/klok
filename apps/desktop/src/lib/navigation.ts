export type PageId = "clock" | "alarms" | "timer" | "stopwatch" | "library" | "settings";

export const NAV_ITEMS: { id: PageId; label: string; description: string; icon: "clock" | "alarm" | "timer" | "stopwatch" | "library" | "settings" }[] = [
  { id: "clock", label: "Relógio", description: "Hora local e próximos compromissos", icon: "clock" },
  { id: "alarms", label: "Alarmes", description: "Horários, recorrência e sons", icon: "alarm" },
  { id: "timer", label: "Timer", description: "Contagens regressivas", icon: "timer" },
  { id: "stopwatch", label: "Cronômetro", description: "Voltas e tempos parciais", icon: "stopwatch" },
  { id: "library", label: "Biblioteca", description: "Músicas locais e playlists", icon: "library" },
  { id: "settings", label: "Ajustes", description: "Preferências, áudio e plataforma", icon: "settings" },
];
