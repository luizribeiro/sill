# Sill contributor instructions

Read `~/.claude/CLAUDE.md` for the user's coding, testing, review, and commit guidelines. Use a code-reviewer subagent before each commit. Include applicable tests with the implementation and keep each commit to one logical change.

Read `PLAN.md` for scope, acceptance criteria, and subagent ownership. Agree on shared interfaces before working in parallel. Keep subagent changes in isolated branches or worktrees and run the relevant checks before integration.

Delegate independent work to subagents whenever practical. Use a lower-cost model for narrow tasks such as checking conventions, reviewing small diffs, and running focused verification.
