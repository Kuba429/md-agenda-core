* #TODO grandparent
  * #TODO parent
    * #TODO child
* #TODO other

# Test Case: include-ancestors nested
### assumptions
* grandparent → parent → child hierarchy
* child's ancestors are [grandparent, parent] (root to direct parent)
* parent's ancestors are [grandparent]
* grandparent has no ancestors (root-level)
* other has no ancestors