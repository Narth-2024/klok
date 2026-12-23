import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { ClockFace } from "./ClockFace";

describe("ClockFace", () => {
  it("renders local time, date, timezone and offset", () => {
    const now = new Date(2026, 11, 23, 7, 5, 9);

    render(
      <ClockFace
        now={now}
        timezoneId="America/Sao_Paulo"
        offsetSeconds={-3 * 3600}
        showSeconds
      />,
    );

    expect(screen.getByTestId("clock-time")).toHaveTextContent("07:05:09");
    expect(screen.getByTestId("clock-date")).toHaveTextContent("2026");
    expect(screen.getByText(/America\/Sao_Paulo/)).toBeInTheDocument();
    expect(screen.getByText(/UTC-03:00/)).toBeInTheDocument();
  });
});
