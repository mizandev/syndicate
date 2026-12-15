# Decisions

One file per choice that would be expensive to reverse or that someone will question later.
Never rewrite an old one: add a new one and mark the old one "Replaced by 000N".

| No. | Decision | Status |
| --- | --- | --- |
| [0001](0001-local-and-free.md) | Everything runs on the user's PC, at no cost | Accepted |
| [0002](0002-cloud-free-tiers-before-ollama.md) | Free cloud AI first, local Ollama last | Accepted |
| [0003](0003-approve-every-post.md) | Nothing is posted without approval | Accepted |
| [0004](0004-search-in-the-terms-own-language.md) | Search each term in the language it is written in | Accepted |
| [0005](0005-no-telemetry.md) | No telemetry; users send logs themselves | Accepted |

Template:

```markdown
# 000N: Title

Status: Accepted, YYYY-MM-DD

**Problem.** What forced a choice.

**Decision.** What we do.

**Other options.** What else was considered, and why not.

**Consequences.** What gets easier, and what gets harder.
```
