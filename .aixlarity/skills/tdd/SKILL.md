---
name: tdd
description: "Use when implementing any feature or bugfix. Enforces RED-GREEN-REFACTOR cycle with test-first approach."
version: 1.0.0
author: Aixlarity (adapted from Hermes Agent / obra/superpowers)
license: Apache-2.0
metadata:
  aixlarity:
    tags: [testing, tdd, development, quality]
    related_skills: [systematic-debugging, writing-plans]
    origin: "Hermes Agent test-driven-development skill"
---

# Test-Driven Development (TDD)

## The Iron Law

```
NO PRODUCTION CODE WITHOUT A FAILING TEST FIRST
```

Write code before the test? Delete it. Start over.

## The Cycle

1. **RED** — Write a test that fails. Run it. Confirm it fails for the right reason.
2. **GREEN** — Write the minimum code to make the test pass. Nothing more.
3. **REFACTOR** — Clean up. Both test and production code. Tests must still pass.

## In the Aixlarity Codebase

```bash
# Run a specific test
cargo test -p aixlarity-core test_name

# Run all tests
cargo test

# Run with output
cargo test -- --nocapture
```

## What Counts as "Minimum Code"

- If the test expects a return value, hardcode it first. Then generalize.
- If the test expects an error, return the error. Do not add error handling for cases no test covers yet.
- Resist the urge to "finish" the function. Let the next test drive the next behavior.

## When to Skip (Ask the User First)

- Throwaway prototypes that will be deleted within the session.
- Generated code (e.g., provider adapter boilerplate).
- Configuration files.

## Decision List

End with the choices you made that the user did not specify. Put the one with the most effect on the result first. Number each decision, letter the alternatives, and mark the one you used. Include scope, definitions, and edge cases you filled in. A reply such as `1b, 2a` changes only those items. Skip the list if you decided nothing for the user. Include behavior that the spec left open.

- `1. Empty input: a. return an error (used) / b. return an empty list`
- `2. Test level: a. unit (used) / b. integration`
