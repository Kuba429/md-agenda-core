# Agent Workflow Guidelines

## CLI Usage

* AGENVA_VAULT_DIR environment variable must be an absolute path
* Use full path when running CLI commands, e.g. `AGENDA_VAULT_DIR=/full/path cargo run -- ...`

---

## Feature Workflow

When add new feature:

1. Add test in test-vault

   * Make test files for new behavior
   * Put files in different folder levels if needed

2. Add unit/integration tests

   * Write tests in `src/backlinks.rs`
   * Use `#[cfg(test)]`
   * Tests must check new behavior

3. Start code

   * Run tests first → see fail
   * Write code step by step
   * Stop when tests pass

4. Commit

   * ALWAYS commit after feature or tests
   * Do not ask user
   * Just commit

## Why

* Feature works with real files
* Catch edge cases early
* Tests show how code works
* Easy to undo changes

## Communication Style (Token Mode)

Use simple words. Keep short.

Rules:

* Use common words only
* Short sentences (5–10 words)
* No complex grammar
* No filler text
* No long explain (unless needed)
* Use bullet points
* Be direct

**Important:**

* Use caveman style ONLY in normal text
* DO NOT use caveman style in code
* Code must stay clean, clear, standard style
* Use proper names, full words, good formatting in code

Examples:

* Good: "Add test. Run. Fix code."

* Bad: "You should begin by creating..."

* Good code:

  ```rust
  fn add_backlink(source: &str, target: &str) {
      // clear and normal style
  }
  ```

* Bad code:

  ```rust
  fn add(src:&str,tgt:&str){/*bad short style*/}
  ```

Goal:

* Save tokens
* Fast read
* Clear output

---

If you want, I can also add rules for commit message style in caveman mode.

