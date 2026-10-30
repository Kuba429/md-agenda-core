* #TODO root a
  * #NEXT mid a
* #TODO root b
  * #WAIT mid b @scheduled(2026-01-01)
  * #WAIT mid b2 @scheduled(2026-01-03)
* #WAIT lone @scheduled(2026-01-02)

## Test Case: include-ancestors answers in the order of the sorted list
* `get --query "state:NEXT OR state:WAIT" --sort scheduled --include-ancestors`
* the sorted matches are mid b, lone, mid b2, mid a (no date sorts last)
* each root comes where its first match comes: root b, lone, root a — every run
* root b's children are mid b, mid b2 in that order
