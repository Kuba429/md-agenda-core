- TODO keep me @priority(1)

## Test Case

`set --property` takes `key=value` or `key(value)`. Anything else is refused
with 400 and nothing is written — it used to be skipped, so the answer was
200 "task updated" having changed nothing.

### assumptions
* `set --property bogus` on line 1 answers 400 naming `bogus`, the file unchanged
* `set --property ok=1 bogus` is refused whole: nothing is written
* `set --property due=2026-12-13 --property "size(L)"` answers 200 and writes both
