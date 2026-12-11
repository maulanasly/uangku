# ADR-0011: Account Email and CSRF Tokens

- **Status:** Accepted
- **Date:** 2026-12-11

## Context

Before strangers can sign up on a public server, an account must belong to whoever reads
its email address, a forgotten password must be recoverable without the owner's help, and
another website must not be able to act with a visitor's session (WEB-066 to WEB-068).

## Decision

**Email** goes over SMTP (`UANGKU_SMTP_URL`), so any provider works. Unencrypted SMTP to
another machine is refused. Without it nothing changes: nobody is asked to confirm an
address, and `--set-password` resets passwords. A half-finished setup stops the server.

**Confirming an address**

- Until then an account reaches only its own sign-in state. One check does this: the
  `AuthUser` extractor refuses with `403 email_unverified`, and `Space` builds on it.
  Only the endpoints that lead to a confirmed account take `SessionUser`.
- The link works for 24 hours, and only while signed in to that account. Otherwise a
  stranger could sign up with someone's address and have them confirm it with one click.
  This also makes links safe from mail scanners that open them.
- A mistyped address can be corrected until one is confirmed. Tokens remember the
  address they went to, so earlier links stop working.
- Existing accounts, and those made with `--add-user`, count as confirmed. Invited people
  confirm theirs too: an invite proves who sent it, not who reads the address.

**Resetting a password**

- The link works once, for 1 hour. Using it ends every session and cancels other links,
  confirms the address, and sends a notice.
- The answer is the same, as fast, whether or not the account exists. Email is limited to
  5 per hour per account and per client.
- Links start with `UANGKU_PUBLIC_URL`, never the `Host` header, which the sender of a
  request chooses. Tokens sit after the `#`, and only their hash is stored.

**CSRF**

- Each change made with the session cookie carries `X-CSRF-Token`, a hash of the session's
  secret. Sign-in and `/api/auth/me` return it, and other sites cannot read those answers.
- `SessionUser` checks it, so every endpoint with a signed-in user is covered. Requests
  with an `Authorization` header are exempt: browsers never add one on their own.
- If another tab signed in again, the web client fetches the new token and retries once,
  but only for the same account.

## Consequences

- New endpoints get both checks by taking `Space` or `AuthUser`. Taking `SessionUser`
  opens an endpoint to unconfirmed accounts.
- Pages left open from before this release must be reloaded once before saving.
- With open sign-ups, the sign-up form still says when an address has an account. Sign-up
  attempts are limited per client.
- Unconfirmed accounts are kept; nothing removes them yet.
- A confirmed address cannot be changed yet.
