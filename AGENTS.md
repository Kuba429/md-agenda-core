# Agent Workflow Guidelines

## Feature Implementation Workflow

When implementing new features, follow this process:

1. **Add test scenario to test-vault**
   - Create test files that exercise the new behavior
   - Place files at varying levels of nestedness when applicable

2. **Add unit/integration tests**
   - Write tests in `src/backlinks.rs` under the `#[cfg(test)]` module
   - Tests should verify the new behavior

3. **Start implementing**
   - Run tests first to see them fail
   - Implement incrementally until tests pass

4. **Commit changes**
   - ALWAYS commit changes automatically when asked to implement features or add tests
   - Do not ask for confirmation - just commit


This ensures:
- The feature works with realistic test data
- Edge cases are considered upfront
- Tests serve as living documentation
- Reversability



