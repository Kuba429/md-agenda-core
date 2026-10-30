* #TODO root
  * #NEXT mid
    * #TODO leaf

## Test Case: include-ancestors keeps the subtree include-children resolved
* `get --query state:NEXT --include-children --include-ancestors`
* answers root (an ancestor) > mid (matched) > leaf (mid's child)
