# Agent Guidelines

Instructions for AI coding agents working in the Murklet repository.

## Language and tone

- Use **British English (`en-GB`)** consistently across all documentation, in-code comments, docstrings, error messages, and commit messages (for example: *optimise*, *behaviour*, *defence*, *colour*, *licence*, *normalise*, *artefact*, *initialise*). Avoid Americanisms.
- Write in plain, direct, no-nonsense prose. Explain the **purpose** and **why** behind a module, type, or invariant so both human developers and LLMs can reason about the code without guessing. Avoid filler and restating obvious syntax.

## Spec-driven workflow and repository hygiene

- Temporary working specifications, design scratchpads, and agent plans must live exclusively under `.specs/` (which is gitignored). Never scatter temporary markdown plans, notes, or checklists across the repository.
- Canonical project skills live under `.agents/skills/` (`murklet-feature-slice`, `murklet-architecture-review`, `murklet-security-audit`). Use them when implementing features, reviewing changes, or auditing security boundaries.
- Durable architectural decisions belong in `docs/adr/` following the minimal format in `docs/adr/README.md`. Keep ADRs short and factual — no invented teams, rollout dates, or process theatre.
- Work in small, verifiable steps. Do not introduce speculative abstractions, unused traits, or unrequested dependencies.

## Rust standards

Follow `docs/conventions.md` strictly. In particular:

- **No arbitrary `.unwrap()` or `.expect()`** in production code. Model failure modes explicitly and propagate errors with `?`. Reserve `.expect()` for provable invariants with a brief explanation, or for tests.
- **No gratuitous `.clone()`** or lazy workarounds to silence the borrow checker. Design ownership, borrowing, and lifetimes cleanly.
- **Clean architecture:** Keep strict boundaries between transport (HTTP), origins, policy, image processing, and caching. Prefer explicit domain types over primitive obsession.
- **Testing:** Practise test-driven development where practical. Cover edge cases, security boundaries, and invariants with focused unit and integration tests.

## Git and commits

- Follow **Git Flow** (`main`, `develop`, `feature/*`, `release/*`, `hotfix/*`), **SemVer**, and **Conventional Commits** as documented in `docs/conventions.md`.
- Keep commits atomic and scoped to a single logical change.
- Never commit secrets, local editor state, or files from `.specs/`.

<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:46cd31e7 -->
## Beads Issue Tracker

This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.

### Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work
bd close <id>         # Complete work
```

### Rules

- Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists
- Run `bd prime` for detailed command reference and session close protocol
- Use `bd remember` for persistent knowledge — do NOT use MEMORY.md files

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/core-concepts/sync-concepts.md for details and anti-patterns.

## Agent Context Profiles

The managed Beads block is task-tracking guidance, not permission to override repository, user, or orchestrator instructions.

- **Conservative (default)**: Use `bd` for task tracking. Do not run git commits, git pushes, or Dolt remote sync unless explicitly asked. At handoff, report changed files, validation, and suggested next commands.
- **Minimal**: Keep tool instruction files as pointers to `bd prime`; use the same conservative git policy unless active instructions say otherwise.
- **Team-maintainer**: Only when the repository explicitly opts in, agents may close beads, run quality gates, commit, and push as part of session close. A current "do not commit" or "do not push" instruction still wins.

## Session Completion

This protocol applies when ending a Beads implementation workflow. It is subordinate to explicit user, repository, and orchestrator instructions.

1. **File issues for remaining work** - Create beads for anything that needs follow-up
2. **Run quality gates** (if code changed) - Tests, linters, builds
3. **Update issue status** - Close finished work, update in-progress items
4. **Handle git/sync by active profile**:
   ```bash
   # Conservative/minimal/default: report status and proposed commands; wait for approval.
   git status

   # Team-maintainer opt-in only, unless current instructions forbid it:
   git pull --rebase
   bd dolt push
   git push
   git status
   ```
5. **Hand off** - Summarize changes, validation, issue status, and any blocked sync/commit/push step

**Critical rules:**
- Explicit user or orchestrator instructions override this Beads block.
- Do not commit or push without clear authority from the active profile or the current user request.
- If a required sync or push is blocked, stop and report the exact command and error.
<!-- END BEADS INTEGRATION -->

<!-- BEGIN BEADS CODEX SETUP: generated by bd setup codex -->
## Beads Issue Tracker

Use Beads (`bd`) for durable task tracking in repositories that include it. Use the `beads` skill at `.agents/skills/beads/SKILL.md` (project install) or `~/.agents/skills/beads/SKILL.md` (global install) for Beads workflow guidance, then use the `bd` CLI for issue operations.

### Quick Reference

```bash
bd ready                # Find available work
bd show <id>            # View issue details
bd update <id> --claim  # Claim work
bd close <id>           # Complete work
bd prime                # Refresh Beads context
```

### Rules

- Use `bd` for all task tracking; do not create markdown TODO lists.
- Run `bd prime` when Beads context is missing or stale. Codex 0.129.0+ can load Beads context automatically through native hooks; use `/hooks` to inspect or toggle them.
- Keep persistent project memory in Beads via `bd remember`; do not create ad hoc memory files.

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/core-concepts/sync-concepts.md for details and anti-patterns.
<!-- END BEADS CODEX SETUP -->
