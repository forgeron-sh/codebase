---
name: nf-bench
description: Run a bench, a measured choice between options (Nanofactory method). Use when a decision depends on comparing libraries, tools, designs or ways of working, when the owner asks to compare or benchmark options, or when "which one should we use?" has no evidence yet.
---

# Run a bench

Read `.nanofactory/METHOD.md` section 5 first if it is not in context.

1. **Frame.** Create `work/benches/BEN-nnnn-slug/` from `.nanofactory/templates/bench/` (next `BEN` number). Write the problem, who asked and for what, the constraints taken from accepted decisions and `work/architecture.md`, and the criteria weighted `must`, `high`, `low`. `status = "researching"`.
2. **Research.** List candidates. Drop those that break a constraint, with the reason. What is learnt and worth keeping becomes `RES` entries (`nf-decide`).
3. **Options.** Keep two to four, side by side in the table.
4. **Try.** `status = "trying"`. Write one script in `try/` that runs the same small task against each option and measures the criteria. One throwaway folder per option. Results in the table, with the command that produced them.
5. **Workshop.** `status = "workshop"`: show the owner the table. Append each round to `rounds.md` (who, what was shown, what was said, what it changes). Loop until the owner has what they need.
6. **Recommend.** One option, the confidence, the evidence. `status = "recommended"`.
7. **Decide.** Write a `proposed` decision with `from = "BEN-nnnn"` (`nf-decide`): gain, risk and size from the measures; the delta writes the libraries, tools or conventions chosen. `status = "decided"` once the owner accepts it.

Keep it proportionate: a timebox in the frame, and a bench can be dropped (`status = "dropped"`) when the answer becomes obvious.
