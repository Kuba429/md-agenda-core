* #TODO open_unscheduled
* #TODO open_scheduled_day1 @scheduled(2026-07-06)
* #NEXT open_scheduled_day2 @scheduled(2026-07-07)
* #TODO open_scheduled_outside_week @scheduled(2026-07-20)
* #DONE done_scheduled_day2 @scheduled(2026-07-07)
* #DONE done_unscheduled
* #ARCHIVED archived_scheduled_outside_week @scheduled(2026-07-20)

# Test Cases

## Test Case: week view query — (open states) OR (scheduled on a visible day)
### query
* `(-state:DONE AND -state:ARCHIVED) OR (property:scheduled=2026-07-06 OR property:scheduled=2026-07-07)`

### assumptions
* the left branch matches every task that is neither DONE nor ARCHIVED, whether or not it is scheduled: open_unscheduled, open_scheduled_day1, open_scheduled_day2, open_scheduled_outside_week
* the right branch additionally matches tasks the state branch rejects but that are scheduled on a visible day: done_scheduled_day2
* done_unscheduled is rejected by both branches
* archived_scheduled_outside_week is ARCHIVED and scheduled outside the week → rejected by both branches
* 5 tasks should match

### regression
* the grep strategy for an OR used to keep only the more selective branch, so this query grepped for `@scheduled(2026-07-06)` alone and returned only day 1 — the tasks of every other day were never read off disk
