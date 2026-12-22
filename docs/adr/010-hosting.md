# ADR-010: One Container, No Serverless

## Status

Accepted. Replaces the AWS Lambda and Google Cloud Run setups of the Go server, which are on the branch `v1`.

## Context

The Go server also ran on AWS Lambda and Cloud Run. That needed Terraform for two clouds, a mode without background work, an endpoint for an outside scheduler, secrets read from AWS at the start, and limits that count per instance. The sibling projects have dropped Lambda.

## Decision

- Fairshare is **one container and PostgreSQL**. [`deploy/compose.yml`](../../deploy/compose.yml) is the supported setup, with HTTPS and nightly backups. [`render.yaml`](../../render.yaml) is there to try it out.
- The server runs its own jobs every 15 minutes: recurring expenses, exchange rates and clean-up. Each due date is claimed in the database, so two servers on one database do not book it twice.
- **Limits that must survive a restart are in the database**: sign-in codes per address, invitations per day, reminders, and how many receipts and requests may wait. Limits against bursts (writes per minute, requests per address, uploads, imports and AI per hour) are counted in memory. That is right for one server. Several servers would each allow the full rate.
- **Receipts** go to a folder, the database or an S3-compatible bucket.
- The image has no shell and no package manager, runs as an unprivileged user, and checks its own health with `server health`. **Docker does not restart an unhealthy container by itself**, and a watcher that could needs control over Docker, which is a bigger risk than the fault it fixes. The server ends when it cannot recover, and Docker restarts it then.
- A **CDN** in front is possible and not part of the setup. Whoever adds one also has to close the direct way to the server.

## Consequences

### Positive

- One setup to test, and CI starts it, backs it up and restores it.
- No outside scheduler, and no route that runs jobs for whoever has a secret.

### Negative

- No scale to zero. A free Render service sleeps instead, and books recurring expenses when it wakes.
