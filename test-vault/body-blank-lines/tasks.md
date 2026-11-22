* TODO paragraphed task
    first paragraph

    second paragraph
* TODO next task
    its body

* TODO last task, whose text the notes below are (C10)

# Test case
## Blank lines inside a task body
### parse
* a blank line between two indented lines is part of the body
* the trailing blank line before the next task is not
### set --body
* rewriting the body drains the interior blank lines too, leaving no orphans
