# Naming

Applies to new code and code you touch. Never rename contract-bound names (JSON fields, DB columns, env vars, route params).

- Do not use `From` or `Of` as connectors in function names: `view(person)`, not `user_from_entity(person)`.
- Keep names to 1 to 3 words and let the module or type carry context: `GroupService::create`, not `GroupService::create_group`.
- No type suffixes (`users_vec`, `config_map`). Whole words, no invented abbreviations.
