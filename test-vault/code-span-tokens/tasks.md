- Run `grep #urgent` on the logs #TODO #ops
- Call  Bob #TODO @due(2026-10-12) @who(me)
- Write the `#TODO` docs #DONE

## Test Case

A `#tag` inside inline code is text, not a tag: the tag reader and a tag edit
leave it alone, and removing a property takes one space beside it, never
every double space on the line (R21).

### assumptions
* line 1 reads tags `ops` only, its title keeps `` `grep #urgent` ``, and `tag:urgent` finds no task
* `--remove-tag urgent` on line 1 leaves the line as it is
* `--add-tag urgent` on line 1 appends ` #urgent`: the one in code does not count as carried
* `--property due` (no value) on line 2 gives `- Call  Bob #TODO @who(me)`: the title's double space stays
* line 3's state is `DONE`, and `--state TODO` changes `#DONE`, not the `#TODO` in code
