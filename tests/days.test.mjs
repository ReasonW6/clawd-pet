// Days as memory and the recap count them, the recap's weeks and months, and the weekly card
// (ui/days.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { ymd, parseDay, addDays, weekday, memDayAt, dayMinute, longDay, cardWeek, weekRange, weekCard, periodStart, periodDays, shiftPeriod, durationText, timeOn } = await import("../ui/days.js");

test("days count on across months, years and leap days", () => {
  assert.equal(ymd(new Date(2026, 0, 5, 23, 59)), "2026-01-05");
  assert.equal(parseDay("2026-03-01").getTime(), new Date(2026, 2, 1).getTime());
  assert.equal(addDays("2026-12-31", 1), "2027-01-01");
  assert.equal(addDays("2028-03-01", -1), "2028-02-29");
  assert.equal(addDays("2026-03-01", -1), "2026-02-28");
  assert.equal(addDays("2026-12-19", 0), "2026-12-19");
  assert.equal(weekday("2026-12-14"), 0); // a Monday
  assert.equal(weekday("2026-12-20"), 6); // a Sunday
  assert.equal(longDay("2026-01-05"), "2026年1月5日");
});

test("memory's day starts at 05:00", () => {
  assert.equal(memDayAt(new Date(2026, 11, 19, 4, 59).getTime()), "2026-12-18");
  assert.equal(memDayAt(new Date(2026, 11, 19, 5, 0).getTime()), "2026-12-19");
  assert.equal(memDayAt(new Date(2027, 0, 1, 1).getTime()), "2026-12-31");
});

test("times of day are in the order they come within one such day", () => {
  assert.equal(dayMinute("05:00"), 0);
  assert.equal(dayMinute("23:59"), 18 * 60 + 59);
  assert.equal(dayMinute("00:00"), 19 * 60);
  assert.ok(dayMinute("02:00") > dayMinute("23:00"));
  assert.ok(dayMinute("06:00") < dayMinute("04:59"));
});

test("the weekly card is about last week, but on Sunday evening this one", () => {
  // Sunday 2026-12-20, the week from Monday 2026-12-14.
  const sunday = (h) => cardWeek(memDayAt(new Date(2026, 11, 20, h).getTime()), new Date(2026, 11, 20, h));
  assert.equal(sunday(18), "2026-12-07");
  assert.equal(sunday(19), "2026-12-14");
  // Monday's small hours are still Sunday for memory.
  const night = new Date(2026, 11, 21, 3);
  assert.equal(cardWeek(memDayAt(night.getTime()), night), "2026-12-14");
  const morning = new Date(2026, 11, 21, 9);
  assert.equal(cardWeek(memDayAt(morning.getTime()), morning), "2026-12-14");
  const wednesday = new Date(2026, 11, 23, 21);
  assert.equal(cardWeek(memDayAt(wednesday.getTime()), wednesday), "2026-12-14");
});

test("a week is written with its month once, or twice across months", () => {
  assert.equal(weekRange("2026-12-07"), "2026年12月7日–13日");
  assert.equal(weekRange("2026-12-28"), "2026年12月28日–1月3日");
  assert.equal(weekRange("2026-11-30"), "2026年11月30日–12月6日");
});

test("the card counts the week's tasks and says how late it got", () => {
  const days = {
    "2026-12-14": { done: [1, 2], last: "18:30" },
    "2026-12-16": { done: [0], last: "01:15" },
    "2026-12-19": { done: [3], last: "23:40" },
    "2026-12-21": { done: [9], last: "04:00" }, // the next week
  };
  const card = weekCard(days, "2026-12-14", "2026-12-24");
  assert.deepEqual(card, {
    when: "上周",
    range: "2026年12月14日–20日",
    total: 6,
    sub: "最晚忙到 1:15，辛苦啦",
    tasks: [3, 0, 0, 0, 0, 3, 0],
    seen: [true, false, true, false, false, true, false],
  });
  // On its own Sunday it is this week's; worked only till evening, it's said lightly.
  assert.equal(weekCard({ "2026-12-15": { done: [1], last: "21:05" } }, "2026-12-14", "2026-12-20").when, "这周");
  assert.equal(weekCard({ "2026-12-15": { done: [1], last: "21:05" } }, "2026-12-14", "2026-12-20").sub, "最晚忙到 21:05～");
  assert.equal(weekCard({ "2026-12-15": { done: [1] } }, "2026-12-14", "2026-12-20").sub, "");
  // Nothing done: no card.
  assert.equal(weekCard({ "2026-12-15": { done: [0], last: "10:00" } }, "2026-12-14", "2026-12-20"), null);
  assert.equal(weekCard({}, "2026-12-14", "2026-12-20"), null);
});

test("the recap's periods start, run and move on as the calendar does", () => {
  assert.equal(periodStart("day", "2026-12-19"), "2026-12-19");
  assert.equal(periodStart("week", "2026-12-20"), "2026-12-14");
  assert.equal(periodStart("month", "2026-12-19"), "2026-12-01");
  assert.deepEqual(periodDays("day", "2026-12-19"), ["2026-12-19"]);
  assert.equal(periodDays("week", "2026-12-28").at(-1), "2027-01-03");
  assert.equal(periodDays("month", "2026-02-01").length, 28);
  assert.equal(periodDays("month", "2028-02-01").length, 29);
  assert.equal(periodDays("month", "2026-12-01").at(-1), "2026-12-31");
  assert.equal(shiftPeriod("day", "2026-12-31", 1), "2027-01-01");
  assert.equal(shiftPeriod("week", "2026-12-28", -1), "2026-12-21");
  assert.equal(shiftPeriod("month", "2026-12-01", 1), "2027-01-01");
  assert.equal(shiftPeriod("month", "2026-01-01", -1), "2025-12-01");
});

test("a length of time is said as the recap shows it", () => {
  assert.deepEqual(durationText(0), [0, "分钟"]);
  assert.deepEqual(durationText(59 * 60), [59, "分钟"]);
  assert.deepEqual(durationText(60 * 60), [1, "小时"]);
  assert.deepEqual(durationText(185 * 60), ["3<small>小时</small>5", "分"]);
  assert.deepEqual(durationText(10.5 * 3600), [10.5, "小时"]);
  assert.deepEqual(durationText(150 * 3600), [150, "小时"]);
});

test("a time is said with 今天 on its day, else with the day", () => {
  const now = new Date(2026, 11, 19, 21, 5);
  assert.equal(timeOn(new Date(2026, 11, 19, 9, 3).getTime(), now), "今天 09:03");
  assert.equal(timeOn(new Date(2026, 11, 18, 23, 59).getTime(), now), "2026年12月18日 23:59");
  assert.equal(timeOn(new Date(2025, 0, 2, 0, 0).getTime(), now), "2025年1月2日 00:00");
});
