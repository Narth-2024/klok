import { formatClockTime, formatLocalDate, formatUtcOffset } from "../lib/time";

interface ClockFaceProps {
  now: Date;
  timezoneId: string;
  offsetSeconds: number;
  showSeconds?: boolean;
  showDate?: boolean;
  use24Hour?: boolean;
}

export function ClockFace({
  now,
  timezoneId,
  offsetSeconds,
  showSeconds = true,
  showDate = true,
  use24Hour = true,
}: ClockFaceProps) {
  return (
    <section className="clock-face" aria-label="Relógio local">
      <p className="clock-face__time" data-testid="clock-time">
        {formatClockTime(now, showSeconds, use24Hour)}
      </p>
      {showDate ? (
        <p className="clock-face__date" data-testid="clock-date">
          {formatLocalDate(now)}
        </p>
      ) : null}
      <p className="clock-face__zone">
        {timezoneId} <span aria-hidden="true">·</span> {formatUtcOffset(offsetSeconds)}
      </p>
    </section>
  );
}
