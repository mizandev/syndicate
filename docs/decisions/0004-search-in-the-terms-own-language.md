# 0004: Search each term in the language it is written in

Status: Accepted, 2026-12-14

**Problem.** Google News has an edition per language. A term searched in the wrong edition
finds little or nothing.

**Decision.** Search each term only in its own language by default. A niche can opt in to
having AI translate its terms and search other languages too.

**Other options.** Translating everything always: uses up free AI limits and brings in
stories nobody asked for.

**Consequences.** Predictable results. Bengali typed in English letters is taken as English
and finds nothing, so the app says which terms came back empty.
