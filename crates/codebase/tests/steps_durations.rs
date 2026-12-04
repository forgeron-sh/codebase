//! MIS-0052: the durations of the report of a workflow are written as the summary of the run
//! writes them. The two functions are in two crates that do not depend on each other
//! (`deny.toml`), so the parity is checked here, where both are reachable.

#[test]
fn durations_are_written_as_the_summary_writes_them() {
    for ms in [0, 49, 50, 1_234, 61_960, 300_000, 3_600_000, u64::MAX] {
        assert_eq!(
            codebase_report::steps::duration_text(ms),
            codebase_run::duration_text(ms),
            "{ms}"
        );
    }
}
