<!-- markdownlint-disable MD041 -->

## The product

Fairshare is a self-hosted alternative to Splitwise. People running it themselves should be able to use the existing shared-expense experience without sending their workflow through a hosted expense service. The immediate product goal is to mature the working prototype, not to add features just because comparable apps have them.

## What must survive the port

- Identify and exercise the current core expense workflows before moving the backend. Decide what counts as parity against the working product so a successful Rust migration does not silently remove behavior that users rely on.
- Keep people's existing information usable through the change. Verify key calculations and results against representative data from the old version. Integrate sign-in with RS Auth so the app behaves like part of the same home lab rather than an unrelated service. Verify that a user sees only the information they are meant to see after the switch.
- Preserve a usable client experience. Keeping the existing Flutter application is acceptable; changing the client stack is not a product outcome in itself. The migrated app should feel at least as usable as the existing one for the workflows that are retained.

### Additional project details

- Port the current Go codebase to Rust and use RS Auth for authentication. Retain Flutter if that is practical; Tauri is an option, not a requirement.

## Product identity and scope

- Use the existing logo as the starting point for a recognizable identity across the product. Make sure the mark actually appears where users encounter the app and is usable across ordinary display sizes and contexts. The goal is a usable brand kit, not a new logo for its own sake.
- Test the prototype further before deciding which features are missing. The recording did not specify a full new expense or settlement feature list. Treat new functionality and application-level encryption as follow-up decisions, not port prerequisites.

### Additional project details

- Use the existing logo as the basis for a usable brand kit, and make the logo visible and usable in the apps. Track the Rust port and brand kit separately if missing from GitHub.
- Much is built but not extensively tested. Review what is already working, test further, and identify gaps before expanding scope. E2EE was mentioned but its value for Fairshare was not settled.

## What to validate

A current user can sign in on the migrated release and complete a representative expense workflow with equivalent results. Someone opening a supported client sees the same product identity and does not have to relearn the app merely because its backend changed.
