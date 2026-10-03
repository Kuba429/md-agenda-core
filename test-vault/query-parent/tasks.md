* #TODO garden @id(1)
  * #TODO weed
  * #DONE plant
    * #TODO water
* #TODO house @id(2)
  * #TODO paint #garden
* #TODO unindexed
  * #TODO orphan

# Test Case
## parent: names the tasks directly under the task wearing that @id
* `parent:1` answers weed and plant — not water, which is a grandchild
* `parent:1 OR tag:garden` answers weed, plant and paint: parent is a term like any other
* `parent:1 AND -state:DONE` answers weed
* `-parent:1 AND state:DONE` answers nothing: plant is the only DONE task and it is under garden
* `parent:9` answers nothing: no task wears that id
