+++
id = "DEC-nnnn"
title = "The choice, as a sentence"
status = "proposed"         # proposed | accepted | rejected | superseded; only a human changes it
kind = "product"            # product | architecture | process
gain = "What we gain."
risk = "What we risk."
size = "S"                  # XS | S | M | L | XL
size_means = "What the size stands for here."
review_if = "The signal that should make us look at it again."
from = "human"              # PIT-nnnn | BEN-nnnn | QST-nnnn | a ticket | human
superseded_by = ""
amended_by = []
+++

## Context

What made a choice necessary.

## Decision

What is decided, precisely enough to apply.

## Options set aside

Each real alternative, and why it was not chosen.

## Consequences

What this makes easier, harder, or impossible. Where it applies.

## Delta

Entries of `work/product.md` and `work/architecture.md`, applied by hand in the same pull request when the decision is accepted:

- `+ FEAT-nnnn` ...
- `~ CNV-nnnn` ...
- `- TRP-nnnn` ...
