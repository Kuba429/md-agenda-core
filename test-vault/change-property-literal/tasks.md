- Pay the rent #TODO @cost(10)

## Test Case

`change --property` writes the value exactly as given. A value holding `$`
replacing a property the line carries was read as a regex replacement:
`$0` became the old token, `$$` a single `$`, `$name` nothing (R20).

### assumptions
* `--property cost '$5 $0 $$ $name ${1}'` on line 1 writes `@cost($5 $0 $$ $name ${1})`, the line otherwise as it was
