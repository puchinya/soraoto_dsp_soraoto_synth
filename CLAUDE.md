# Claude Code instructions

Claude Code must follow the repository-wide rules in [`AGENTS.md`](AGENTS.md). This file is only the Claude Code entry point; it does not redefine the shared workflow, document authority, or product behavior.

## Claude Code routing

1. Read [`AGENTS.md`](AGENTS.md) before planning, investigating, or editing.
2. Start document lookup at [`docs/README.md`](docs/README.md) and inspect only the relevant specification and design.
3. For the shared Plugin ABI, plugin UI, or conformance rules, look into `../soraoto_dsl/docs/specs/soraotoDSL/`.
4. Use `rtk gh` for GitHub operations and `rtk git` for local Git operations.

Do not treat implementation code as overriding the normative specification.
