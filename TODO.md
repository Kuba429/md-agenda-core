# Query DSL Implementation Plan

## Syntax

```
tag:foo                    # has tag foo
-tag:foo                   # does NOT have tag foo
property:bar               # has property bar
property:bar=baz           # property bar equals "baz"
-property:bar=baz          # property bar does NOT equal "baz"
content:"meeting"          # contains "meeting" (quoted string)
content:meeting            # contains "meeting" (unquoted ident)
state:TODO                 # state is TODO

# Composability
tag:foo AND property:bar=baz
tag:foo OR tag:bug
(tag:foo OR tag:bug) AND property:priority=high
-tag:foo_bar AND property:bar=baz
```

## Backwards Compatibility

- Add new `--query` flag to `Get` command
- Keep all existing flags (`--tag`, `--property`, `--content`, `--state`, `--exclude-state`)
- Existing flags combine with AND logic (same as current)
- `--query` and existing flags combine with AND logic
- If backward-incompatible changes are needed, copy the function/struct and rename the old one with `_dep` suffix - never modify old logic

## Implementation Steps

### 1. Create `src/query.rs` - Tokenizer/Lexer

Define token types:

- `TAG` - `tag:` prefix
- `PROPERTY` - `property:` prefix
- `CONTENT` - `content:` prefix
- `STATE` - `state:` prefix
- `AND` - `AND` keyword
- `OR` - `OR` keyword
- `LPAREN` - `(`
- `RPAREN` - `)`
- `MINUS` - `-` (negation prefix)
- `EQUALS` - `=`
- `IDENT` - unquoted string value
- `QUOTED_STRING` - `"..."` quoted string value

Implement `tokenize(input: &str) -> Result<Vec<Token>, QueryError>`

### 2. Create `src/query.rs` - AST

```rust
pub enum FilterExpr {
    Tag { negate: bool, value: String },
    Property { negate: bool, key: String, value: Option<String> },
    Content { negate: bool, query: String },
    State { state: String },
    And(Box<FilterExpr>, Box<FilterExpr>),
    Or(Box<FilterExpr>, Box<FilterExpr>),
}
```

### 3. Create `src/query.rs` - Parser

Implement `parse(tokens: Vec<Token>) -> Result<FilterExpr, QueryError>`

Grammar (precedence: AND > OR, like boolean logic):

```
expr       := or_expr
or_expr    := and_expr (OR and_expr)*
and_expr   := unary (AND unary)*
unary      := MINUS? atom
atom       := LPAREN expr RPAREN | tag_expr | property_expr | content_expr | state_expr
tag_expr        := TAG (IDENT | QUOTED_STRING)
property_expr   := PROPERTY IDENT (EQUALS (IDENT | QUOTED_STRING))?
content_expr     := CONTENT (IDENT | QUOTED_STRING)
state_expr       := STATE (IDENT | QUOTED_STRING)
```

### 4. Create `src/query.rs` - Evaluator

Implement `evaluate(expr: &FilterExpr, task: &Task) -> bool`

Each variant checks the task:
- `Tag`: check `task.tags.contains(value)`, apply negate
- `Property`: check `task.properties.get(key)`, apply negate
- `Content`: case-insensitive substring match on `task.content`, apply negate
- `State`: check `task.state == state`
- `And`: evaluate both sides, return lhs && rhs
- `Or`: evaluate both sides, return lhs || rhs

### 5. Create `src/query.rs` - Public API

```rust
pub fn parse_and_evaluate(query: &str, tasks: &[Task]) -> Result<Vec<Task>, QueryError>
```

Parses query, evaluates against each task, returns matching tasks.

### 6. Add `--query` Flag to CLI (`src/cli.rs`)

Add to `Get` command:
```rust
#[arg(long)]
query: Option<String>,
```

### 7. Integrate in `handle_get_filtered_tasks` (`src/cli.rs`)

Add after existing filter chain:
```rust
if let Some(ref q) = query {
    let expr = query::parse(q)?;
    tasks = tasks.into_iter().filter(|t| query::evaluate(&expr, t)).collect();
}
```

### 8. Unit Tests (`src/query.rs`)

Test each component:
- Tokenizer: valid/invalid inputs
- Parser: all expression types, nesting, precedence
- Evaluator: each filter type against sample tasks
- Integration: `parse_and_evaluate` end-to-end

### 9. Integration Tests (`src/integration_tests.rs`)

- Create `test-vault/query_dsl/` scenario with tasks having various tags, properties, states, content
- Write test cases for:
  - Simple: `tag:foo`
  - Negation: `-tag:foo`
  - Property: `property:bar=baz`
  - AND: `tag:foo AND property:bar=baz`
  - OR: `tag:foo OR tag:bug`
  - Nested: `(tag:foo OR tag:bug) AND -state:DONE`
  - Combined with existing flags