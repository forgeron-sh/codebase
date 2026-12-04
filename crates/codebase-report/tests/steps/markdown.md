### check

| | Check | Conclusion | Duration | Detail |
| --- | --- | --- | --- | --- |
| ✓ | fmt | success | 1.2s |  |
| ✗ | clippy | failure | 31.0s | x#clippy exit 101 |
| ✓ | test (linux) | success | 4.2s | flaky |
| - | test (darwin-arm64) | skipped |  | platform darwin-arm64 |
| - | docs | skipped |  | when is false |
| - | lint | skipped |  | not affected |
| - | deploy | skipped |  | blocked by clippy |
| - | late | skipped |  | after a failure |
| ✗ | slow | timed_out | 300.0s | y#slow |
| ! | stop | cancelled | 2.0s |  |
| ✗ | done | failure |  | clippy failure |
| ✓ | ok-gate | success |  |  |

