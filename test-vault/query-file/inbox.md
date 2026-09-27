* #TODO inbox_task
* #DONE inbox_done

# Test Case
## file: narrows a query to one file
* `file:inbox.md` answers inbox_task and inbox_done, and nothing from notes/daily.md
* `file:notes/daily.md AND state:TODO` answers daily_task only
* `-file:inbox.md` answers every task outside inbox.md
* the path is the vault-relative one a task id carries, matched whole — `file:daily.md` matches nothing
