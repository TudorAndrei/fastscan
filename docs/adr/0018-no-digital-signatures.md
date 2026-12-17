# 0018. Digital signatures are out of scope

- Status: Accepted
- Sources: spec section 9.1; commit `5b4d1d2`

## Context

The first spec listed digital signatures in PDFs as a P3 feature.

## Decision

Digital signatures are out of scope. The spec table shows "—" as priority and "Out of scope" as
status.

## Consequences

- No signing code, certificate handling or key storage is in the engine or the app.
- PDF protection is limited to AES-256 passwords (ADR 0010).

## Alternatives considered

- Keep signatures as a P3 item. The repository does not record why this was not done.
