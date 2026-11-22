- Read https://example.org/page#TODO for context
- TODO See https://example.org/notes#ops later
- TODO Pay the bill, then #urgent.
- glued#TODO text
- ##TODO twice
- (#TODO) in brackets
- TODO Read [see #inlabel here](https://example.org) first
- TODO Open [[note #inwiki]] today
- TODO After [a link](https://example.org) #after

## Test Case

A tag starts the line or follows whitespace, and ends the line or meets whitespace or closing
punctuation. `#` inside a URL or glued to a word is text, so a link with a fragment is no tag.

### assumptions
* `get` lists lines 2, 3, 7, 8 and 9
* line 2 reads no tags: `#ops` is the URL's fragment
* line 3 reads tags `urgent`: a comma and a full stop end a tag
* `tag:ops` finds nothing
* a tag inside a link's text is no tag (D125): line 7 and line 8 read no tags, `tag:inlabel` and
  `tag:inwiki` find nothing
* a tag right after a link is a tag: line 9 reads `after`
