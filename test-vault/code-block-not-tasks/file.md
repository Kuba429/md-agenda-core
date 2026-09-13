- #TODO document the syntax
  - ```markdown
- #TODO flush left example
# a heading inside code
    - #DONE nested example
  ```
  - #TODO real subtask after code
- #TODO tidy up

# Test Case: what a code block contains is not outline
### assumptions
* the grep finds 3 tasks: document the syntax, real subtask after code, tidy up
* the two task-looking lines inside the code block are not tasks, flush left or indented
* document the syntax has 1 child: real subtask after code
* real subtask after code's parent is document the syntax, even though a heading-looking line sits between them inside the code block
* tidy up is a root task with no parent
