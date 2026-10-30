## Test Case: prose after a blank line under a bullet is the bullet's text

Expected: `bullet` gives `note` the text `note\nfirst line\n\nlater prose` and the
body `- child`; `search-bullets` answers `later prose` as part of `note`, not as a
line of its own.

- note
  first line

  later prose
  - child
