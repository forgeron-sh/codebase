//! `codebase run <target>...` (MIS-0026). Stub of the tests commit: it runs nothing.

use std::process::ExitCode;

use codebase_run::{Millis, OnFailure};
use codebase_tools::Platform;

/// What the command line asked for.
pub(crate) struct Options {
    pub(crate) targets: Vec<String>,
    pub(crate) jobs: Option<u32>,
    pub(crate) on_failure: OnFailure,
    pub(crate) kill_grace: Millis,
    pub(crate) platform: Option<Platform>,
}

pub(crate) fn run(options: &Options) -> ExitCode {
    let _unused = (
        &options.targets,
        options.jobs,
        options.on_failure,
        options.kill_grace,
        options.platform,
    );
    ExitCode::SUCCESS
}
