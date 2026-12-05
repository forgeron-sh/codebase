# Notebook

The traps that reviews found and that are not blocking. One file per trap, `NB-nnnn-<slug>.md`, written from the "Notebook candidates" of a review in the mission's bookkeeping pull request, read by every coder and reviewer, never deleted, only added.

Each note names a file and a commit and has a `status`: `open`, `fixed` or `obsolete`. A note says what the trap is, why it matters, and what a test or a rule would look like that catches it.

A coder reads the notes that touch the paths of its mission. A mission that fixes a trap says so in its Log and the note becomes `fixed`.
