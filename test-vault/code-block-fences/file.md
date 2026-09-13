* #TODO fence variants
  * #TODO tilde fence
    ~~~python
    def f():

        return "```"
    ~~~
  * #TODO four backticks
    ````md
    ```
    - #TODO inside a nested example
    ```

    ````
  * #TODO tilde does not close backticks
    ```
    ~~~
    - #TODO still code
    ```
  * #TODO uneven fences
      ```
  code with less indent than its fence
- #DONE not a task because the fence is still open

         ```
  * #TODO after uneven fences
* #TODO unclosed fence owner
  ```
  * #TODO seen despite the unclosed fence

# Test Case: fence variants
### assumptions
* fence variants has 5 children: tilde fence, four backticks, tilde does not close backticks, uneven fences, after uneven fences
* a tilde fence is closed by tildes, not by backticks inside it
* a four-backtick fence is not closed by three backticks inside it
* a backtick fence is not closed by tildes
* a closing fence may be indented differently from its opening fence, and the lines between are code whatever their indent
* unclosed fence owner has 1 child: seen despite the unclosed fence, since a fence that is never closed hides nothing
* none of the three task-looking lines inside fences is a task
