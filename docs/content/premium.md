# Premium currency

`economy/premium.ron` turns on a premium currency for a game ([D102](../decisions.md)). It is **data, never real money**: the kit has no payment code. A creator who sells credits does it on their own site, then credits the account here.

```mermaid
flowchart LR
    F[economy/premium.ron<br/>on, max_credit] --> A[Admin or editor<br/>Credit]
    A --> C{on and amount<br/>within max_credit?}
    C -- no --> R[refused, nothing written]
    C -- yes --> B[(premium_balances)]
    A --> L[(admin_log: premium_credit)]
```

## The file

| Field | Meaning | Default |
|---|---|---|
| `on` | turns the currency on; off means nothing can be credited | `false` |
| `max_credit` | the most one credit may add (1 to 1000000000) | `10000` |

The file is optional: without it the currency is off. Example:

```ron
(on: true, max_credit: 10000)
```

## Crediting

- **Editor**: the moderation screen, card **Premium currency** (admins only). The account name and the amount; the action asks for confirmation and logs who credited whom.
- **`tools/admin`**: the same action, for the terminal.

Each credit is one row in the balance table and one `admin_log` row (`premium_credit`, with the amount), in the same transaction. The balance is kept in the database, not in the content.

## What is not built

- Players do not see their balance yet, and no content spends it. Cosmetic items or convenience limits are the creator's choice and come with their own content types.
- The editor does not show a balance on the account screen; the credit toast says the new balance.
