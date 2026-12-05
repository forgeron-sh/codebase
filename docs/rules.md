# The level 1 rules: `max_size` and `forbids_content`

A level 1 rule is a `[[rule]]` with exactly one primitive (`design/03` section 3.2). This page documents the two that read a file as a whole, added with MIS-0091 for the hygiene rules of the layer `base` (`design/17` section 8). The JSON Schema is `schema/codebase-1.json`.

Both look at the files of the projects the rule selects (`for`), and each file belongs to its nearest project: a file of `apps/web` is not looked at again for the project `.`. `paths` narrows them, relative to the project; `/x` is relative to the root of the repository; a glob without a `/` stands for that name at any depth (as in `forbids`). A glob that starts with `!` leaves out what it matches; without a glob that does not start with `!`, every file is looked at.

## `max_size`

```toml
[[rule]]
id = "max-file-size"
for = "*"
max_size = { bytes = 512000, paths = ["!**/*.lock", "!**/*.snap"] }
```

A file over `bytes` bytes (a file of exactly `bytes` is accepted) is a finding, `CBK-0324`, that names the file and its size. `bytes` is required.

## `forbids_content`

```toml
[[rule]]
id = "no-private-key"
for = "*"
forbids_content = { regex = '-----BEGIN (RSA |EC )?PRIVATE KEY-----', paths = ["!docs/**"], per = "file" }
```

A file whose text has a match of `regex` anywhere in it is a finding, `CBK-0325`, one for each file (`per = "file"` is the only value, and the default), at the 1-based line where the first match starts. The finding never carries the matched text, only the file, the line and what the rule's `message` and `fix` say.

- The expression is not anchored (`file_matches` is, from the first to the last character). `^` and `$` are the ends of the file unless the expression starts with `(?m)`, which makes them the ends of a line.
- A file with a NUL byte in its first 8 KiB is binary and is skipped. A file that is not valid UTF-8 is matched as bytes, not converted.
- An expression that does not compile is a mistake of the contract: `CBK-0301`, exit 2, before any file is read.

Example, a conflict block (a lone `=======` is also the underline of a Markdown heading, so the block is matched whole):

```toml
forbids_content = { regex = '(?m)^<<<<<<< [^\n]*\n(?:[^\n]*\n)*?=======\r?\n(?:[^\n]*\n)*?>>>>>>> ' }
```

## Codes

| Code | Meaning |
| --- | --- |
| `CBK-0301` | a regular expression does not compile (also `file_matches`) |
| `CBK-0324` | a file over the size `max_size` allows |
| `CBK-0325` | a file with a text `forbids_content` forbids |
