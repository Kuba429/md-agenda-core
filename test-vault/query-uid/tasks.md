* #TODO first @id(1)
* #TODO second @id(2)
* #DONE third @id(3)
* #TODO unindexed
- a plain bullet @id(4)

# Test Case
## uid: names tasks by their durable id
* `uid:1 OR uid:3` answers first and third, wherever they are — one request for many ids
* `uid:4` answers nothing: a plain bullet wearing an id is not a task
* `uid:9` answers nothing
