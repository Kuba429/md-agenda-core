# Recurring events and tasks: design notes (2026-12-12)

The user (2026-12-12): "consider adding recurring events. think about syntax, how to handle, how to
display in calendar and week views/queries." These are design notes only, with nothing built yet.
The decisions marked **(you)** are the user's to make, and *Questions* at the end collects them.

## Where things stand

- A date is a property, `@scheduled(2026-12-15)` or `@scheduled(2026-12-15T09:00)`. Clients
  declare which keys are dates (`dateProperties` in the web config), and `deadline`, `capturedAt`
  and `doneAt` are dates too.
- Views do not ask core for a date range. The calendar, week, timetable and day views fetch with a
  filter query (`buildFilterQuery`) and bucket the tasks by `task.properties[dateProperty]` in the
  browser (`calendar/agenda.ts`, `timetable/timetable-scene.ts`, `day/day-rows.ts`). nvim does the
  same through `Fetch.group_tasks`.
- Core has no clock. `date --expr` resolves `today±N` natively and hands anything else to GNU
  `date -d`. Every date arrives from the client.
- A finished task is stamped through `doneAt` by the web's `setTaskState`. A menu act is a token
  edit in the browser, and only a write that core computes goes through `repository.mutate`.

Recurrence touches every layer: the syntax and the next occurrence (core), the expansion into a
range (core), completion (core and both clients) and the views. **It is a spec matter**: every
client must agree on what "next Monday's occurrence" is, so the rule lives in core, the behaviour
goes in `wiki/spec/`, and no client computes a date itself.

## 1. Syntax

### Options

**A. A `@repeat(...)` property beside the date (recommended).**
```
- TODO Pay rent @scheduled(2026-12-01) @repeat(monthly)
- TODO Standup @scheduled(2026-12-14T09:30) @duration(15m) @repeat(weekdays)
- TODO Water plants @scheduled(2026-12-13) @repeat(every 3 days, from done)
- TODO Team retro @scheduled(2026-12-18T15:00) @repeat(every 2 weeks until 2027-06-30)
- TODO Dentist @scheduled(2026-12-20) @repeat(yearly)
```
- The date stays a plain date, so every existing reader keeps working unchanged: sorting by
  `scheduled`, `property:scheduled=…` filters, the views' bucketing, nvim, the desktop. A client
  that knows nothing about recurrence shows the next occurrence.
- `@repeat` is one value with a small grammar of its own (below), parsed by core only.
- It reads as language, the way `@duration(15m)` already does.

**B. org-mode style cookies inside the date.** `@scheduled(2026-12-01 +1m)`, `++1w`, `.+3d`.
- Compact, and familiar to org users.
- But it changes what a date value is. Every `property:scheduled=2026-12-01` filter, every text
  sort and every client's date parser has to learn to strip the cookie, and a client that doesn't
  shows garbage. Rejected for that reason.

**C. RFC 5545 RRULE as written.** `@rrule(FREQ=WEEKLY;BYDAY=MO,WE)`
- Exact and standard, with a direct path to iCal export.
- Unreadable and untypeable in a plain-text vault. Keep it as core's internal form and as an
  export format, not as the syntax.

### The `@repeat` grammar (proposal)

```
repeat   := freq [ "," mode ] [ "until" DATE | "x" COUNT ]
freq     := "daily" | "weekly" | "monthly" | "yearly" | "weekdays"
          | "every" N unit                       # every 2 weeks, every 3 days
          | "every" daylist                      # every mon, wed, fri
          | "monthly on" ( DAYNUM | ORDINAL WEEKDAY )   # monthly on 15 · monthly on last fri
unit     := "day(s)" | "week(s)" | "month(s)" | "year(s)"
mode     := "from done"                          # the next date counts from completion
```
- The anchor is the date property itself (`scheduled`, or whichever date the vault names as the
  recurrence anchor, default `scheduled`). `@repeat` without a date is an error: core reports it
  and the line is not recurring.
- `weekly` with no day list repeats on the anchor's weekday; `monthly` on the anchor's day of the
  month.
- Core normalises the value into an RRULE subset (FREQ, INTERVAL, BYDAY, BYMONTHDAY, BYSETPOS,
  UNTIL, COUNT) and answers it in the JSON (`recurrence: {rule, text}`). Clients show `text` and
  never parse the value themselves.
- A value core cannot read is answered as `recurrence: {error}`. The line stays a normal task, and
  clients show the chip in its error colour. Nothing is dropped or rewritten.
- Language: English keywords only. The web's language-parsed inputs (duration) are English too.

### Exceptions

- **Skip one:** `@skip(2026-12-22,2027-01-05)` holds the occurrences that will not happen.
- **Move or change one:** the occurrence is *detached*. A new plain line is written beside the
  series (`- TODO Standup @scheduled(2026-12-23T10:00) @of(42)`, `@of` naming the series' `@id`),
  and its date is added to the series' `@skip`. The series keeps its single line, and an exception
  is an ordinary task every client already shows.
- This is why a recurring line needs an `@id` (minted on first detach, as other acts mint them).

## 2. Two kinds: an event that repeats, a task that repeats

**(you)** Do both kinds exist, and how are they told apart?

1. **A repeating task** (pay rent): one thing to do at a time. Marking it done advances it to the
   next date.
2. **A repeating event** (standup): every occurrence exists, and none is "done" in a way that
   moves the series.

Proposal: one syntax, two behaviours, told apart by state.
- A line with a **done-able state** (TODO and the like) is a repeating task.
- A line in a state the vault names `eventStates` (default: a new `EVENT` state in the vocabulary),
  or with no state if plain bullets ever become queryable, is a repeating event.

Core already has the state vocabulary as config, so this is one more config key, not a new concept.

### Completing a repeating task

Done on a repeating task is a **core-computed write** (`repository.mutate`, `--no-write`), never a
browser token edit. That keeps both clients identical. In one write, core:
1. computes the next occurrence after the current anchor (default), or after the completion day
   (`from done`), skipping `@skip` dates;
2. shifts the anchor to it, and shifts every other date on the line (`deadline`) by the same
   amount;
3. puts the state back to the vault's first state (or `repeatResetState`);
4. records the completion: `@lastDone(2026-12-15)` on the line, plus a history line in the body
   (`  - DONE 2026-12-15`) if the vault keeps a logbook. **(you)**: the line only, the body, or the
   logbook module?
5. ends the series once `until` or the count is passed: the task stays DONE and keeps its
   `@repeat` as history, and nothing advances.

An overdue repeating task (anchor in the past, not done) is overdue **once**, not once per missed
occurrence. Done then advances to the first occurrence after today (org's `++`), never into the
past, so missed weeks don't pile up. **(you)**: is that the right default? org's default `+` steps
one interval at a time.

The client passes "today" (`--today 2026-12-15`), so core stays clock-free.

## 3. Handling in core

- **Parse:** `@repeat` becomes `recurrence` on the task JSON, holding `rule`, `text` and `error`.
- **Next occurrence:** a pure function `next_after(rule, anchor, after, skips) -> Option<Date>`.
  It is the single implementation, property-tested (monotone, never on a skipped date, respects
  until/count, month-end).
- **Expansion:** `get --expand-from 2026-12-01 --expand-to 2027-01-04 [--query …]`. Each recurring
  task in range answers once per occurrence:
  - `id` is the series' id, plus `occurrence: "2026-12-08"`, and the date property is replaced by
    the occurrence's date, time kept.
  - Non-recurring tasks pass through unchanged, so a view makes one call and gets everything.
  - Without the flags, `get` answers each task once with its anchor, as today.
  - The range is the client's, so there is no clock. A cap guards against a runaway, for example
    `daily` over ten years: refuse more than N occurrences per task and say so.
- **Calendar maths:** core has no date library today. Add `jiff` or `chrono` (weekday, month
  length, adding months), or write the civil-date arithmetic by hand (days-from-civil). Prefer
  the crate: recurrence is where hand-written date code goes wrong.
- **Month end:** `monthly` from the 31st clamps to the last day of shorter months (Feb 28/29).
  RRULE instead skips those months; clamping is what people mean by "monthly on the 31st".
  **(you)**: confirm clamp.
- **Times and zones:** wall-clock times as written, with no zones; the vault has none. A
  `09:30` standup is 09:30 every day, across DST.
- **Mutations:**
  - `change --state` on a recurring task does the advance from §2.
  - `occurrence-skip --id --date` adds to `@skip`.
  - `occurrence-detach --id --date [--set …]` writes the exception line and the skip.
  - Each comes with a `--no-write` answer, like the others.
- **Query DSL:** `property:repeat` already matches "has a repeat", so nothing new is needed to
  filter. `-property:repeat` gives the one-offs.

## 4. Display

**Principle:** a view that is a *range of days* expands; a view that is a *list of things* does not.

### Calendar (month)

- Each day cell shows every occurrence in it, with a small ↻ before the title.
- **Repeating task:** only the current occurrence (the anchor) is the real, actionable task. Later
  occurrences are *ghosts*: dimmed and not draggable. Clicking a ghost opens the series. Past
  occurrences show only what was done, from `@lastDone` and the history; there are no fake done
  copies.
- **Repeating event:** every occurrence is drawn at full strength, since each is "real" and none
  is done.
- Ghosts use the theme's dim role rather than a new colour (one token, for the theme work).

### Week and timetable

- Timed occurrences become blocks at their time, and `@duration` gives their height.
- **Dragging an occurrence** asks "Move only this one, or the whole series?":
  - *Only this one* runs `occurrence-detach` with the new date and time.
  - *Whole series* shifts the anchor and keeps the rule. For a weekly-on-day rule that is moved
    to another weekday, it also changes the day list.
  - Escape cancels and writes nothing. (Drag rules live in the spec's drag pages, so this is a
    **spec** addition.)
- **Changing the state of an occurrence:**
  - On a task, done is allowed only on the current occurrence; on a ghost it asks "Mark the
    current one done?" or is refused.
  - On an event, done on an occurrence detaches it, marking that occurrence as attended.
    **(you)**: is that worth having at all?

### Day view and agenda

Same as the week view for one day: occurrences in time order, then the untimed ones
(`dayAgenda`'s order).

### Lists, kanban, tables, query blocks

- No expansion. The task appears once, with its anchor date and a "↻ weekly" chip (`text` from
  core).
- Sorting by `scheduled` sorts by the next occurrence, which is what an agenda list wants.
- A table can show a "Repeats" column from `recurrence.text`.

### Outline, nvim and desktop

- The outline shows `@repeat(...)` as a chip, like other properties, labelled with core's `text`.
- Editing the chip writes the raw value back and core re-reads it. A bad value shows the error
  chip.
- nvim's agenda views pass `--expand-from/--expand-to` for date-range sections. Its list sections
  show the ↻ text.
- The desktop shows the chip only until it draws dated views.

### Capture

The capture form gets a "Repeats" field beside the date. Its free text goes into `@repeat`, with
core's `text` echoed back as a live preview ("every 2 weeks on Friday").

## 5. Edge cases to pin before building

- The anchor date is edited by hand: the rule re-anchors and the next occurrences move with it.
- `@repeat` is removed: the line becomes a one-off on its current anchor.
- A skip date that is not an occurrence is ignored, and no error is raised.
- A detached exception line is deleted: the occurrence stays skipped (it was moved), with no
  silent resurrection. **(you)**
- The series' `@id` collides or is missing when detaching: mint first, as other acts do.
- `every mon, fri` anchored on a Wednesday: the anchor is not an occurrence. Is the first
  occurrence the anchor, or the next match? Proposal: the next match on or after the anchor, the
  way RRULE does with DTSTART.
- A time on the anchor and none in the exception, or the reverse.
- `until` before the anchor: zero occurrences, so an error chip.
- A very long expansion range: the cap, and the message saying so.
- Two clients completing the same occurrence: the second write fails the compare-and-swap and
  re-reads. The anchor has already moved, so nothing advances twice.
- Undo of a completion: one undo restores the old anchor, state and history in one step.

## 6. Phases

1. **Core grammar and next occurrence.** `@repeat` parsed into `recurrence`, `next_after` with
   property tests, the date crate. No client change.
2. **Core completion.** `change --state` advances (§2), with `--today`, `--no-write` and
   `@lastDone`. The web `setTaskState` and nvim's state change go through core for recurring
   tasks.
3. **Core expansion.** `get --expand-from/--expand-to`, the cap, then skip and detach.
4. **Web.** Calendar, week, timetable and day views expand, with ghosts, the drag question, the
   chip and the capture field. Then a spec page, `wiki/spec/recurrence.md`.
5. **nvim agenda sections.** Then the desktop chip.

Phases 1–2 alone already make "pay rent monthly" work everywhere. Phase 3 is what puts the
standup on every Monday of the calendar.

## Questions (for the decision round)

1. Syntax A, `@repeat(...)` beside a plain date: yes? (rec. yes)
2. Two kinds, repeating tasks and repeating events, told apart by a configured event state such
   as `EVENT`? Or tasks only for now? (rec. tasks first, events in phase 3)
3. Where does a completion go: `@lastDone` on the line, a history line in the body, or the logbook
   module? (rec. `@lastDone` plus a body line)
4. Overdue then done: jump to the first occurrence after today, or step one interval at a time?
   (rec. after today)
5. Monthly on the 31st: clamp to month end, or skip months without one? (rec. clamp)
6. Dragging an occurrence asks "only this one / the whole series": spec rule for every client?
   (rec. yes, a spec rule)
7. Can an event occurrence be marked done (attended)? (rec. not at first)
8. Does a deleted exception line keep its occurrence skipped? (rec. yes)
