* #TODO parent task
    some body prose
    * #TODO child one
        * #TODO grandchild
    * #NEXT child two

# Test Case: set returns the written task, resolved
### assumptions
* `set` answers with the same task shape as `get` and `change` — body and children resolved
* setting a field on the parent (a tag here) must not answer with an empty body and no children
* a client caches what a command returns, so a stripped task reads as "this task has no subtasks"
