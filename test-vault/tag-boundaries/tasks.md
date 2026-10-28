- Read https://example.org/page#TODO for context
- See https://example.org/notes#ops later #TODO
- Pay the bill #TODO, then #urgent.
- glued#TODO text
- ##TODO twice
- (#TODO) in brackets

## Test Case

A tag starts the line or follows whitespace, and ends the line or meets whitespace or closing
punctuation. `#` inside a URL or glued to a word is text, so a link with a fragment is no tag.

### assumptions
* `get` lists lines 2 and 3 only
* line 2 reads no tags: `#ops` is the URL's fragment
* line 3 reads tags `urgent`: a comma and a full stop end a tag
* `tag:ops` finds nothing
