# Refactor Plan: md-agenda-core

Goal:
- increase reusability
- reduce complexity
- introduce clear boundaries

STRICT RULES:
- follow steps in order
- do NOT combine steps
- after EACH step:
  - project compiles
  - tests pass
- do NOT introduce new abstractions outside this plan
- do NOT change task model semantics (states, properties, etc.)

---

## STEP 1 — Introduce Config (remove env dependency) ✅ DONE

1. Create:
   struct AgendaConfig {
       pub vault_dir: PathBuf,
   }

2. Find ALL usages of:
   - std::env::var
   - std::env::set_var

3. Remove env dependency:
   - replace with explicit AgendaConfig

4. Update all public entry points to accept config:
   - tasks_get
   - tasks_ids_get
   - grep functions
   - mutation functions

5. Propagate config through internal calls

6. Ensure:
   - no global state
   - no env usage remains

---

## STEP 2 — Introduce TaskRepository abstraction ✅ DONE

1. Define trait:
   trait TaskRepository {
       fn load_tasks(&self) -> Result<Vec<Task>>;
       fn save_tasks(&self, tasks: &[Task]) -> Result<()>;
   }

2. Implement:
   struct MarkdownTaskRepository {
       config: AgendaConfig
   }

3. Move ALL filesystem-related logic into repository:
   - reading files
   - writing files
   - vault traversal

4. Refactor:
   - tasks_get → repo.load_tasks()
   - mutation functions → use repo

5. Ensure:
   - no direct filesystem access outside repository

---

## STEP 3 — Introduce generic group_by ✅ DONE

1. Implement generic function:
   fn group_by<K: Eq + Hash>(
       tasks: &[Task],
       key_fn: impl Fn(&Task) -> Option<K>
   ) -> HashMap<K, Vec<&Task>>

2. Refactor existing grouping functions:
   - tasks_group_tag
   - tasks_group_date
   - tasks_group_by_property

   → rewrite using group_by internally

3. Keep existing public APIs unchanged (wrappers)

4. Ensure:
   - no duplicated grouping logic remains

---

## STEP 4 — Introduce transformation helpers ✅ DONE

1. Implement reusable helpers:

   fn filter_tasks<'a>(
       tasks: &'a [Task],
       f: impl Fn(&Task) -> bool
   ) -> Vec<&'a Task>

   fn sort_tasks_by(
       tasks: &mut [Task],
       cmp: impl Fn(&Task, &Task) -> Ordering
   )

2. Refactor codebase:
   - replace inline filtering logic with filter_tasks
   - replace inline sorting logic with sort_tasks_by

3. Do NOT introduce chaining API
   - keep simple functional style

4. Ensure:
   - reduced duplication
   - consistent transformation patterns

---

## STEP 5 — Refactor grouping usage across codebase ✅ DONE

1. Identify all places where:
   - grouping is done manually

2. Replace with:
   - group_by

3. Remove duplicated logic

4. Ensure:
   - grouping logic exists in ONE place only

---

## STEP 6 — Introduce TaskIndex (basic version) ✅ DONE

1. Create:
   struct TaskIndex {
       pub by_id: HashMap<String, Task>,
       pub by_tag: HashMap<String, Vec<String>>,
   }

2. Build index from Vec<Task:
   - populate by_id
   - populate by_tag

3. Keep implementation simple:
   - no premature optimization
   - no complex synchronization

4. Add constructor:
   fn build(tasks: &[Task]) -> TaskIndex

---

## STEP 7 — Integrate TaskIndex minimally ✅ DONE (available for use)

1. Identify read-heavy operations:
   - tag-based grouping
   - ID lookups

2. Use TaskIndex where it simplifies logic

3. Do NOT:
   - rewrite entire system around index
   - introduce caching complexity

4. Ensure:
   - behavior unchanged
   - code becomes simpler (not more complex)

---

## STEP 8 — Cleanup ✅ DONE

1. Remove:
   - duplicated grouping implementations
   - redundant helper logic

2. Ensure module separation:
   - config
   - repository
   - task logic
   - utils (grouping, filtering)

3. Verify:
   - no env usage
   - no direct filesystem usage outside repo
   - grouping centralized
   - transformations reusable

4. Final check:
   - compile
   - tests pass
   - no dead code
