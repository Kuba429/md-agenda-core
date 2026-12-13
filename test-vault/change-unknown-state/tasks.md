- TODO keep me

## Test Case

`change --state` with a word that is not one of the vault's states is refused
with 400 and writes nothing: written, `- BOGUS keep me` is no task any more, and
the task would vanish from every view.

### assumptions
* `change --state BOGUS` on line 1 answers code 400 and the file is unchanged
* `change --state DONE` on line 1 answers 200 and writes `- DONE keep me`
