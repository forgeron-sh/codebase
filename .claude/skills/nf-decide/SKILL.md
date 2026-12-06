---
name: nf-decide
description: Write a decision or a research entry (Nanofactory method). Use when two real options exist, when the owner asks to decide or record something, when a choice would change an accepted decision, or when something learnt must be kept with its sources. For a choice that needs measuring, use nf-bench first.
---

# Decide, or learn first

Read `.nanofactory/METHOD.md` section 3 first if it is not in context.

## Is the answer known?

- The options are clear and the evidence is in hand: write a decision.
- The choice depends on options to measure: `nf-bench`.
- Something learnt must outlive the session: write a research entry.

## A research entry

1. Copy `.nanofactory/templates/research.md` to `work/research/RES-nnnn-slug.md`, next `RES` number.
2. Facts with their sources and dates; never a figure without its source. Set `checked` and `feeds`.

## A decision

1. Copy `.nanofactory/templates/decision.md` to `work/decisions/DEC-nnnn-slug.md`, next `DEC` number.
2. Context, decision, options set aside with their reason, consequences; `kind`, `gain`, `risk`, `size`, `review_if`, `from`.
3. Write the `## Delta`: the entries of `work/product.md` and `work/architecture.md` it adds, changes or removes. Apply it only when the decision is accepted, in the same pull request.
4. Leave `status = "proposed"`. Only a human accepts, rejects or supersedes.
5. When it replaces an accepted decision, say so in the context; the old one gets `superseded_by` (or `amended_by`) when the new one is accepted, by the human.
6. Never rewrite the body of an accepted decision.

Tell the owner, in a few lines, what is proposed and what they must decide.
