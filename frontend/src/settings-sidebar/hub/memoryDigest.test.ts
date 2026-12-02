import { describe, expect, it } from "vitest";
import { DIGEST_DEFAULT, digestSummary, inputToMinute, minuteToInput, type ScheduleView } from "./memoryModel";

const view = (over: Partial<ScheduleView> = {}): ScheduleView => ({
  id: "morning-digest",
  trigger: "morning_digest",
  days: [0, 1, 2, 3, 4],
  minute: 540,
  enabled: true,
  known: true,
  lastDate: null,
  deliveredDate: null,
  ...over,
});

describe("morning digest helpers", () => {
  it("turns a minute of the day into a time input value and back", () => {
    expect(minuteToInput(540)).toBe("09:00");
    expect(minuteToInput(21 * 60 + 5)).toBe("21:05");
    expect(minuteToInput(-4)).toBe("00:00");
    expect(minuteToInput(5000)).toBe("23:59");
    expect(inputToMinute("09:30")).toBe(570);
    expect(inputToMinute("9:05")).toBe(545);
    expect(inputToMinute("24:00")).toBeNull();
    expect(inputToMinute("09:60")).toBeNull();
    expect(inputToMinute("")).toBeNull();
    expect(inputToMinute("nine")).toBeNull();
  });

  it("starts on weekdays at nine", () => {
    expect(DIGEST_DEFAULT).toEqual({ days: [0, 1, 2, 3, 4], minute: 540 });
  });

  it("says what is set, in plain words", () => {
    expect(digestSummary(undefined)).toMatch(/^Off\./);
    expect(digestSummary(view())).toBe("On: weekdays at 9 AM. If the laptop is asleep it still runs when you are back, up to four hours late.");
    expect(digestSummary(view({ enabled: false, days: [5, 6], minute: 570 }))).toBe("Off (weekends at 9:30 AM).");
    expect(digestSummary(view({ known: false }))).toMatch(/newer version/);
  });
});
