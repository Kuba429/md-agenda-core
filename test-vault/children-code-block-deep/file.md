* #IN_PROGRESS rebuild the kitchen @project(house) #diy
    * #DELEGATED order cabinets
      * measurements?
        - ~~ask the carpenter first~~
        - options
          - instead of
            - ```ts
              const cabinet = {
                upper: {
                  left: {
                    _width: 60,
                  },
                },
              };

              ```
          - better:
            - ```ts
              const cabinet = {
                upper: {
                  left: {
                    width: 60,
                  },
                },
              };

              ```
        * #TODO confirm the measurements
    * #TODO pick the tiles
      - ```
        grout: grey

        ```
      * #NEXT order tile samples
        - ```txt
          sample A

          sample B
          ```
        * #TODO compare samples
    * #TODO paint the walls
    - #CANCELLED hire a plumber
        - ### plumbing
          - notes
            - ```md
              # not a heading

              - #TODO not a task either
              ```
        - reuse the old pipes
    * #TODO install lights
      - keep it simple
* #TODO clean up

# Test Case: code blocks nested several levels down, with peers at every level
### assumptions
* rebuild the kitchen has 5 children: order cabinets, pick the tiles, paint the walls, hire a plumber, install lights
* order cabinets has 1 child: confirm the measurements, which comes after two code blocks four bullets deep, each ending in a blank line
* pick the tiles has 1 child: order tile samples, which comes after a code block with a blank line
* order tile samples has 1 child: compare samples
* paint the walls, hire a plumber and install lights have no children
* install lights' parent is rebuild the kitchen: the heading-looking line inside a code block above it is code, not a heading
* the task-looking line inside the md code block is not a task
* clean up is a root task with no parent and no children
