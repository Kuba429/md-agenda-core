- #TODO parent with code
  - #TODO existing child
    ```sh
# comment flush left
- not a bullet, flush left

    ```
- #TODO parent whose first bullet is code
    ```
        - fake bullet deep inside code
    ```
    - #TODO real child
- #TODO task with a code body
  ```js
const flush = true;

  ```
  - #TODO subtask under the code body
- #DONE sibling at the end
- #TODO indexed example
  - ```md
    - #TODO an example, not a task
    ```

# Test Case: writes around code blocks
### assumptions
* tests copy this folder to a temporary directory before writing
* adding a subtask to parent with code puts it after the code block, at line 8, indented like existing child, never inside the code
* capturing a subtask into parent whose first bullet is code indents it like real child, not like the bullet inside the code, and puts it at line 13
* the body of task with a code body is the whole code block, flush-left line and blank line included, plus its subtask
* replacing that body leaves no line of the code block behind: sibling at the end follows the task directly
* indexing gives ids to the tasks and leaves the task-looking line inside the code block untouched
* indexing that line on its own is refused, since it is not a task
