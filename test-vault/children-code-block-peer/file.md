* #IN_PROGRESS migrate the blog
    * #DONE export old posts
    * ```sh
      rsync -a old/ new/

      echo done
      ```
    * #TODO rewrite permalinks
    ```yaml
    permalink: /:year/:slug/

    ```
    * #TODO redirect old urls
* #TODO announce the move

# Test Case: a code block as a peer of subtasks
### assumptions
* migrate the blog has 3 children: export old posts, rewrite permalinks, redirect old urls
* a code block written as a bullet between two subtasks, with a blank line inside, does not end the subtree
* a code block written as plain indented text between two subtasks does not end it either
* every subtask's parent is migrate the blog
* the body of migrate the blog carries both code blocks whole, blank lines included
* announce the move is a root task with no parent
