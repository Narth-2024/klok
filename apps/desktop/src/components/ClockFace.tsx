import { formatClockTime, formatLocalDate, formatUtcOffset } from "../lib/time";

interface ClockFaceProps {
  now: Date;
  timezoneId: string;
  offsetSeconds: number;
  showSeconds?: boolean;
}

export function ClockFace({
  now,
  timezoneId,
  offsetSeconds,
  showSeconds = true,
}: ClockFaceProps) {
  return (
    <section className="clock-face" aria-label="Relógio local">
      <p className="clock-face__time" data-testid="clock-time">
        {formatClockTime(now, showSeconds)}
      </p>
      <p className="clock-face__date" data-testid="clock-date">
        {formatLocalDate(now)}
      </p>
      <p className="clock-face__zone">
        {timezoneId} <span aria-hidden="true">·</span> {formatUtcOffset(offsetSeconds)}
      </p>
    </section>
  );
}
