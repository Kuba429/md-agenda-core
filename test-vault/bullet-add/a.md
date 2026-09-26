- Deep @id(d1)
  - child one
  - child two
    - grandchild
      - great-grandchild
- Leaf @id(l1)
  continuation prose
* Starred @id(s1)
- Four @id(f1)
    - four child
- Blank @id(b1)
  - before blank

  - after blank

- Fence @id(k1)
  - child
    ```
- not a bullet
    ```
- After

# Test Case: bullet-add inserts one child line under the bullet wearing a uid
### assumptions
* `--position first` under `d1` lands right after `Deep`, before `child one`, at two spaces
* `--position last` (the default) under `d1` lands after `great-grandchild`, before `Leaf`, at two spaces
* under `l1` (no children) the line lands after the continuation prose, at the default subtask indent
* under `s1` the new line takes the parent's `*` marker
* under `f1` the new line uses the four spaces its existing child uses
* under `b1` the last child lands after `after blank` — the blank line inside the body is content — and before the blank line that ends it
* under `k1` the last child lands after the closing fence, before `After`: the bullet-shaped line inside the fence is code
* every other line of the file is byte for byte as it was
* an unknown uid, an empty text and a multi-line text are refused
* `--file b.md` appends `- new line` at the top level after the last line that is not blank — past the fence, before the trailing blank line
* `--file empty.md` writes the line as the file's first; a file that does not exist is refused
