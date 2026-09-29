## Test Case

`backlinks --path notes/target.md` answers every bullet in another file that
links to `notes/target.md`, with its ancestors and its subtree. A bullet inside
one that already links is not answered again — it is in that bullet's body. The
expected answer is in `backlinks_scenario` in `integration_tests.rs`.

- projects
  - reading list
    - see [[target]] soon #TODO
      - a child that also says [[target]]
      - another child
  - unrelated [[other]]
- `[[target]]` inside code does not count
- [the target](notes/target.md) as a markdown link
