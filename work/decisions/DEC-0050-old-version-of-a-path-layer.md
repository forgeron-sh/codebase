+++
id = "DEC-0050"
title = "The old version of a `path:` layer during an update"
kind = "architecture"
status = "proposed"
supersedes = []
affects = ["DEC-0014", "DEC-0015"]
+++

## Question

`codebase update` renders the old version of each layer (`design/04` §5.2) and uses it as the base of a three-way merge. A `git:` or `gh:` layer is pinned by commit and tree hash, so its old version can be fetched again. A `path:` layer (`path:layers/base`, `path:../../layers/base`) is pinned only by the hash of its files (MIS-0006): once the directory has changed, its old content is gone, and the base cannot be rendered. The official layers are `path:` sources in this repository and in `examples/shop`. How does update get the old version of a `path:` layer?

## Options

a. It does not. A `path:` layer whose files changed since the lock is a base that cannot be reproduced: every file it produces falls back to the two-way merge of `design/04` §5.4 (take the new file where the working file still has the recorded hash, otherwise a conflict without a base). Nothing changes in the lock.

b. When the directory of a `path:` layer is inside a git work tree, the lock also records the commit of that work tree and the git tree id of the directory. Update reads the old version of the layer from that commit with `git` (DEC-0046). Without git, or when the commit is no longer reachable, it falls back to option a.

c. Codebase keeps a copy of every rendered layer in the machine-wide store, by tree hash (`design/04` §6 already plans the store for fetched layers). Update finds the old version there. It works only on the machine that generated the repository, and not in CI.

## Recommendation

**a now, b later if the owner wants three-way updates of `path:` layers.** Option a needs no change of the lock format, is what `design/04` §5.4 already specifies, and loses nothing for `git:` layers, which are the way layers are distributed (DEC-0015). The cost: a repository that uses `path:` layers gets conflicts wherever it changed a managed file, instead of a merge. Option b gives the three-way merge to this repository and the examples, at the price of a lock field and a dependency on history that a shallow clone may not have. Option c is rejected: a merge base that only one machine has makes the result depend on the machine.

The missions of INI-0002 implement option a (it is the fallback the design already has) and test the three-way merge with `git:` layers that the tests build. No mission waits for this decision.

## Reversibility and revisit

Reversibility: H (option b adds an optional field to the lock; option a stays its fallback). Revisit when: the owner wants `codebase update` to merge three-way in a repository whose layers are `path:` sources, for example Codebase's own repository.

## Source

Found while planning INI-0002 (2026-11-23): `design/04` §5 and §6 assume layers fetched from git; MIS-0006 records a `path:` layer by the hash of its files only. Not settled: it waits for the owner.
