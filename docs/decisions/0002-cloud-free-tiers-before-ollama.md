# 0002: Free cloud AI first, local Ollama last

Status: Accepted, 2026-12-14

**Problem.** Drafts need a good model, and many PCs can't run one.

**Decision.** Try Groq, then Gemini, then Cloudflare Workers AI, on their free tiers with
several keys in turn. Then the user's own provider, if any, and Ollama last.

**Other options.** Local first: free without limits, but slow or weak on ordinary PCs.

**Consequences.** Works on any PC with one free key. Free limits cap how much is drafted per
run, and article text is sent to the provider.
