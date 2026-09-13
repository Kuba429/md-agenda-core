- #TODO set up the build
  - #TODO write the config
    - ```ts
      export default {
        entry: "src/main.ts",

      };
      ```
  - #TODO add a watch script
    - notes
      - ```json
        { "watch": true }

        ```
      - #WAIT ask about hot reload
  - #TODO wire up CI
- #TODO ship it

# Test Case: a subtask with a code block as its child bullet, followed by peers
### assumptions
* set up the build has 3 children: write the config, add a watch script, wire up CI
* write the config has no task children, and its body carries its code block whole, blank line included
* add a watch script has 1 child: ask about hot reload, which comes after a code block under a plain bullet
* ask about hot reload's parent is add a watch script
* ship it is a root task with no parent and no children
