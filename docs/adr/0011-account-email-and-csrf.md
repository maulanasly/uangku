# ADR-0011: Account Email and CSRF Tokens

- **Status:** Accepted
- **Date:** 2026-12-11

## Context

Before strangers can sign up on a public server, an account must belong to whoever reads
its email address, a forgotten password must be recoverable without the owner's help, and
another website must not be able to act with a visitor's session (WEB-066 to WEB-068).

## Decision

**Email** goes over SMTP (`UANGKU_SMTP_URL`), so any provider works. Unencrypted SMTP to
another machine is refused. Without it, signing up takes one step with no check of the
address, and `--set-password` resets passwords. A half-finished setup stops the server.

**Signing up** starts with the address alone. A link sent there, good for 24 hours, leads
to choosing a password, and only then is the account made.

- So every account belongs to whoever reads its mailbox, and there are no unconfirmed
  accounts to limit, correct, or clean up. An unfinished sign-up is one row, removed
  within an hour of expiring.
- The form answers the same whether or not the address has an account; only the message
  says which. The earlier design, an account first and confirmation after, could not do
  this: being signed in, or not, gave it away.
- An invite is used up when the account is made, so a mistyped address does not waste it.

**Changing the address** needs the current password, and happens when the link sent to
the new one is opened while signed in to the account that asked. Otherwise a stranger
could give their own account someone's address by having them click.

- The current address is warned when the change is asked for, while a password reset still
  cancels it, and told when it is done.
- A taken address is not revealed here either; its owner gets a message.

**Resetting a password**

- The link works once, for 1 hour. Using it ends every session and cancels other links,
  and sends a notice.
- The answer is the same, as fast, whether or not the account exists. Email is limited to
  5 per hour per address, per account, and per client.
- Links start with `UANGKU_PUBLIC_URL`, never the `Host` header, which the sender of a
  request chooses. Tokens sit after the `#`, and only their hash is stored.

**CSRF**

- Each change made with the session cookie carries `X-CSRF-Token`, a hash of the session's
  secret. Sign-in and `/api/auth/me` return it, and other sites cannot read those answers.
- The `AuthUser` extractor checks it, so every endpoint with a signed-in user is covered. Requests
  with an `Authorization` header are exempt: browsers never add one on their own.
- If another tab signed in again, the web client fetches the new token and retries once,
  but only for the same account.

## Consequences

- New endpoints are covered by taking `Space` or `AuthUser`.
- Pages left open from before this release must be reloaded once before saving.
- A server without email cannot hide whether an address has an account at sign-up.
- `UANGKU_SCAN_CAPTURE_EMAILS` lists addresses, so it must follow an account that changes
  its own.
