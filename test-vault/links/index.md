## Test Case

`links` answers every note in the vault with its tags, and every link between
them. The expected answer for this scenario is in `links_scenario` in
`integration_tests.rs`. The syntax it reads, written inside a fence so none of
it counts:

```
[[wikilink]] [[folder/note|alias]] [[note#heading]] [label](relative/path.md)
```

- a task linking out #TODO #project
  - see [b](notes/b.md) and [[c]], again as [[notes/b|the b note]]
  - a web page [web](https://example.com) is not a note
  - [[Missing Note]] does not exist yet
  - ![picture](img/pic.png) is an attachment
  - ![[id:3]] is a portal, not a link
  - `[[d]]` inside code is not a link
