---
name: architecture-review
description: "Use when evaluating whether a proposed change fits the existing architecture. Prevents layer violations, dependency cycles, and accidental coupling."
version: 1.0.0
author: Aixlarity
license: Apache-2.0
metadata:
  aixlarity:
    tags: [architecture, design, review, modularity]
    related_skills: [code-review, refactoring, writing-plans]
---

# Architecture Review

## Core Principle

Every module should have one reason to change. If a proposed change touches three unrelated modules, the architecture has a coupling problem.

## Aixlarity Architecture Rules

These are the rules from AGENTS.md, enforced during architecture review:

1. **aixlarity-core must stay dependency-light.** Every new dependency needs justification.
2. **Command loading, skill loading, and prompt assembly are separate layers.** Never entangle them.
3. **Trust and sandbox decisions must be explicit.** No silent bypasses.
4. **Offline testability is mandatory.** Core logic must work without API keys.

## Dependency Direction

```
aixlarity-cli → aixlarity-core (one-way only)
aixlarity-core never imports from aixlarity-cli
```

Within aixlarity-core:
```
tools/registry.rs ← tools/*.rs ← agent.rs ← prompt.rs ← app.rs
```

A change that reverses any arrow is an architecture violation.

## Review Questions

For any proposed change, ask:

1. Does this change respect the dependency direction?
2. Does this add a new dependency to aixlarity-core? If yes, is it justified?
3. Does this mix concerns across layers (e.g., prompt logic in a tool file)?
4. Can this be tested offline (without API keys)?
5. Is the trust/permission impact explicit in the output?

## When to Use

- Before any PR that adds a new module or significantly changes existing module boundaries.
- When a refactoring plan proposes moving code between crates.
- When adding a new tool that might need special permissions.

## Decision List

End with the choices you made that the user did not specify. Put the one with the most effect on the result first. Number each decision, letter the alternatives, and mark the one you used. Include scope, definitions, and edge cases you filled in. A reply such as `1b, 2a` changes only those items. Skip the list if you decided nothing for the user.

- `1. Scope: a. this crate only (used) / b. every crate that calls it`
- `2. New dependency: a. a violation (used) / b. accepted with a justification`
