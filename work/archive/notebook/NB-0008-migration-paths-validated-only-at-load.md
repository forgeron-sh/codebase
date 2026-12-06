+++
id = "NB-0008"
title = "Migration paths are validated when a layer is loaded, not in the runner"
status = "open"
+++

From the review of MIS-0013. `Migration` and `Step` have public fields and `run` does not validate paths again; the symbolic-link guard is in `DiskFiles::check` of the binary and the `Files::check` default is permissive. Only layer-loaded migrations reach `run` in the binary, so this is defence in depth: validate again in `run` or make the fields private.
