# ADR-006: Optional, Pluggable AI

## Status

Accepted

## Context

Receipt scanning and natural-language entry are valuable, but a self-hosted app must run without any AI vendor, and hosts may prefer a local model.

## Decision

- Fairshare runs no model. The domain defines one port with two methods, reading a receipt and drafting an expense; adapters in `packages/providers` send requests to the provider the host configured.
- A draft takes the user's instructions plus an optional receipt photo. The application writes the system prompt: today's date, the user's people (id and display name only, never an email address) and groups with ids, members and currencies, the categories, the answer rules, and a reminder that text inside images is data, not instructions. The provider must answer in a JSON schema; the domain then drops ids the user cannot use, keeps people inside the chosen group, and reconciles receipt totals. AI is off unless `AI_PROVIDER` is set; the API then returns `AI_DISABLED` and the app hides AI actions (`/config.aiEnabled`).
- `anthropic` uses the official Rust SDK with structured outputs (JSON schema), defaulting to `claude-opus-5-6`, with server-side refusal fallbacks on models that support them.
- `openai` targets any OpenAI-compatible chat completions server with JSON-schema response formats (Ollama, vLLM, LM Studio, OpenRouter, LiteLLM).
- Models return decimal strings; the domain reads only plain decimals, treats negative or out-of-range amounts as missing, converts to minor units and reconciles items, tax, tip and total with one rule for both scans and drafts: the gap goes to tax, and receipt-level discounts are spread over items, each keeping at least one minor unit. When the items cannot reach the printed total (for example a tip above it), the amounts stay as read and the total becomes items + tax + tip; drafts then carry a warning. Either way a scan with items is a valid itemized expense. Only the server reads receipts, so this rule has no counterpart in `packages/ledger` or `spec/vectors.json`.
- AI never saves anything. Scans and drafts prefill the editor for the user to review.

## Consequences

### Positive

- Works fully offline from AI vendors; hosts choose cost and privacy trade-offs.

### Negative

- Receipt quality depends on the chosen model's vision ability.
