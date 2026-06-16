* #TODO project @priority(high)
  * #DONE task_a @doneAt(2026-06-10)
  * #DONE task_b @doneAt(2026-06-10)
* #DONE standalone @doneAt(2026-06-10)

# Test Case: include-ancestors with properties
### assumptions
* project has two children (task_a DONE, task_b DONE) with doneAt=2026-06-10
* standalone is DONE with doneAt=2026-06-10
* filtering for doneAt=2026-06-10 with include-ancestors should show project as root with task_a and task_b as children, and standalone as separate root