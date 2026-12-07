//! The `codebase` binary: command line and composition root. Nothing depends on it.

mod affected;
mod annotate;
mod cache;
mod capabilities;
mod check;
mod check_update;
mod doctor;
mod engine_tasks;
mod exec;
mod explain;
mod explain_engine;
mod extends;
mod hooks;
mod identity;
mod layers;
mod pending;
mod plan;
mod print;
mod rules_test;
mod run;
mod scaffold;
mod setup;
mod status;
mod tool_add;
mod tool_check;
mod tool_common;
mod tool_outdated;
mod update;
mod workspace;

use std::fs;
use std::process::ExitCode;

use clap::{Arg, ArgAction, ArgMatches, Command};
use codebase_contract::{Date, Diagnostic, codes, parse_with};
use codebase_update::ConflictStyle;

/// The exit status of a contract that is invalid or cannot be read.
const EXIT_INVALID: u8 = 2;

fn command() -> Command {
    Command::new("codebase")
        .version(env!("CARGO_PKG_VERSION"))
        .about("The contract of a repository")
        .subcommand(
            Command::new("check")
                .about("Check the repository against its contract")
                .arg(
                    Arg::new("contract")
                        .long("contract")
                        .action(ArgAction::SetTrue)
                        .help("Validate codebase.toml only; reads no other file"),
                )
                .arg(
                    Arg::new("file")
                        .value_name("FILE")
                        .help("With --contract: the contract to check (default: codebase.toml)"),
                )
                .arg(
                    Arg::new("staged")
                        .long("staged")
                        .action(ArgAction::SetTrue)
                        .conflicts_with("contract")
                        .help("Evaluate only the projects the staged files belong to"),
                )
                .arg(
                    Arg::new("strict")
                        .long("strict")
                        .action(ArgAction::SetTrue)
                        .conflicts_with("contract")
                        .help("Exit 1 on warnings too"),
                )
                .arg(
                    Arg::new("delegates")
                        .long("delegates")
                        .action(ArgAction::SetTrue)
                        .conflicts_with("contract")
                        .help("Run the delegate rules: start their tools (dependency-cruiser, cargo-deny...)"),
                )
                .arg(
                    Arg::new("format")
                        .long("format")
                        .value_name("FORMAT")
                        .value_parser(["text", "json", "sarif", "github"])
                        .default_value("text")
                        .conflicts_with("contract")
                        .help("How findings are printed: text, json, sarif (2.1.0) or github (workflow commands)"),
                )
                .arg(
                    Arg::new("annotate")
                        .long("annotate")
                        .value_name("FORGE")
                        .value_parser(["github"])
                        .conflicts_with("contract")
                        .help("Also post the findings as annotations of a GitHub check run (GITHUB_TOKEN), or print workflow commands when that cannot be done; with --format text only (docs/ci.md)"),
                )
                .arg(
                    Arg::new("sarif-category")
                        .long("sarif-category")
                        .value_name("CATEGORY")
                        .conflicts_with("contract")
                        .help("With --format sarif: the category of the run (default codebase/check; docs/ci.md)"),
                )
                .arg(today_arg()),
        )
        .subcommand(
            Command::new("rules")
                .about("Rules: self-tests")
                .subcommand_required(true)
                .subcommand(
                    Command::new("test")
                        .about("Run each rule against its pass and fail fixtures")
                        .arg(
                            Arg::new("dir")
                                .value_name("DIR")
                                .default_value(".")
                                .help("A directory of rule directories, or one rule directory"),
                        )
                        .arg(
                            Arg::new("skip-missing-tools")
                                .long("skip-missing-tools")
                                .action(ArgAction::SetTrue)
                                .help(
                                    "Skip, with a notice, the delegate rules whose tool is not on the PATH (exit 4 otherwise)",
                                ),
                        ),
                ),
        )
        .subcommand(
            Command::new("commit-msg")
                .about("Check a commit message (Conventional Commits), for the commit-msg hook")
                .arg(Arg::new("file").value_name("FILE").required(true))
                .arg(
                    Arg::new("format")
                        .long("format")
                        .value_name("FORMAT")
                        .value_parser(["text", "json"])
                        .default_value("text"),
                )
                .arg(today_arg()),
        )
        .subcommand(
            Command::new("hook")
                .about("Run the steps of a git hook (what the installed dispatcher calls)")
                .subcommand_required(true)
                .subcommand(
                    Command::new("run")
                        .about("Run the steps of a git hook event: commit-msg or pre-commit")
                        .arg(Arg::new("event").value_name("EVENT").required(true))
                        .arg(
                            Arg::new("no-cache")
                                .long("no-cache")
                                .action(ArgAction::SetTrue)
                                .help("Do not use the task cache for the steps of this run, as `codebase run --no-cache`"),
                        )
                        .arg(
                            Arg::new("json")
                                .long("json")
                                .value_name("FILE")
                                .value_parser(clap::value_parser!(std::path::PathBuf))
                                .help("Also write the run of the steps that are tasks and workflows as JSON (codebase-run/1) to FILE"),
                        )
                        .arg(
                            Arg::new("args")
                                .value_name("ARGS")
                                .num_args(0..)
                                .allow_hyphen_values(true)
                                .help("What git passes to the hook (commit-msg: the message file)"),
                        ),
                )
                .subcommand(
                    Command::new("exec")
                        .hide(true)
                        .about("Internal: run a task of a hook on the staged files, in a snapshot of the index")
                        .arg(
                            Arg::new("digest")
                                .value_name("DIGEST")
                                .required(true),
                        ),
                ),
        )
        .subcommand(
            Command::new("hooks")
                .about("Install the git hooks of the repository: one dispatcher per hook")
                .subcommand_required(true)
                .subcommand(
                    Command::new("install")
                        .about("Write the commit-msg and pre-commit dispatchers where git runs hooks from")
                        .arg(
                            Arg::new("mode")
                                .long("mode")
                                .value_name("MODE")
                                .value_parser(["refuse", "chain"])
                                .default_value("refuse")
                                .conflicts_with("force")
                                .help("Over a hook that is not Codebase's: refuse, or chain (keep it as <name>.codebase-previous and run it after Codebase's steps)"),
                        )
                        .arg(
                            Arg::new("force")
                                .long("force")
                                .action(ArgAction::SetTrue)
                                .help("Replace a hook that is not Codebase's, keeping it as <name>.codebase-backup"),
                        ),
                )
                .subcommand(
                    Command::new("uninstall")
                        .about("Remove the dispatchers and put back the hooks install moved aside"),
                )
                .subcommand(
                    Command::new("status")
                        .about("Per hook: who owns it, its version, and whether it is stale")
                        .arg(
                            Arg::new("json")
                                .long("json")
                                .action(ArgAction::SetTrue)
                                .help("The same, as JSON"),
                        ),
                ),
        )
        .subcommand(
            Command::new("new")
                .about("Create a repository from the layers of a shape")
                .arg(Arg::new("dir").value_name("DIR").required(true))
                .arg(
                    Arg::new("shape")
                        .long("shape")
                        .value_name("SHAPE")
                        .help("The shape (a file of the policy's shapes/ directory)"),
                )
                .arg(
                    Arg::new("policy")
                        .long("policy")
                        .value_name("SOURCE")
                        .help("Where shapes/ and layers/ are: path:<dir>, gh:<owner>/<repo>@<tag> or git:<url>@<tag>"),
                )
                .arg(
                    Arg::new("layer")
                        .long("layer")
                        .value_name("LAYER")
                        .action(ArgAction::Append)
                        .help("Another layer: a name under the policy's layers/, or a source"),
                )
                .arg(
                    Arg::new("defaults")
                        .long("defaults")
                        .action(ArgAction::SetTrue)
                        .help("Take the default of every question, ask nothing"),
                )
                .arg(
                    Arg::new("answers")
                        .long("answers")
                        .value_name("FILE")
                        .help("A TOML file of answers (`id = value`); the rest take their defaults"),
                )
                .arg(
                    Arg::new("into-existing")
                        .long("into-existing")
                        .action(ArgAction::SetTrue)
                        .help("Allow a directory that is not empty: files that exist are kept"),
                )
                .arg(today_arg()),
        )
        .subcommand(
            Command::new("add")
                .about("Add a project from the kind template of a layer")
                .arg(Arg::new("kind").value_name("KIND").required(true))
                .arg(Arg::new("name").value_name("NAME").required(true))
                .arg(
                    Arg::new("lang")
                        .long("lang")
                        .value_name("LANG")
                        .help("The layer (or its language) whose template to render"),
                )
                .arg(
                    Arg::new("set")
                        .long("set")
                        .value_name("KEY=VALUE")
                        .action(ArgAction::Append)
                        .help("An answer to a question of the kind"),
                )
                .arg(
                    Arg::new("accept-moved-tag")
                        .long("accept-moved-tag")
                        .action(ArgAction::SetTrue)
                        .help("Accept a layer whose tag now points at other content, and update the lock"),
                ),
        )
        .subcommand(
            Command::new("update")
                .about("Update the repository to newer versions of its layers")
                .arg(
                    Arg::new("to")
                        .long("to")
                        .value_name("LAYER@REF")
                        .action(ArgAction::Append)
                        .help("Move a layer to a tag (default: the latest release of every layer)"),
                )
                .arg(
                    Arg::new("defaults")
                        .long("defaults")
                        .action(ArgAction::SetTrue)
                        .help("Take the default of every new question, ask nothing"),
                )
                .arg(
                    Arg::new("answers")
                        .long("answers")
                        .value_name("FILE")
                        .help("A TOML file with the answers to the new questions (`id = value`)"),
                )
                .arg(
                    Arg::new("dry-run")
                        .long("dry-run")
                        .action(ArgAction::SetTrue)
                        .help("Print what would change, with a diff of each file; write nothing"),
                )
                .arg(
                    Arg::new("conflict")
                        .long("conflict")
                        .value_name("STYLE")
                        .value_parser(["markers", "rej", "ours", "theirs"])
                        .default_value("markers")
                        .help("What to do where both sides changed the same lines"),
                )
                .arg(
                    Arg::new("accept-moved-tag")
                        .long("accept-moved-tag")
                        .action(ArgAction::SetTrue)
                        .help("Accept a layer whose tag now points at other content (its base becomes two-way)"),
                )
                .arg(
                    Arg::new("continue")
                        .long("continue")
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all(["abort", "status", "handoff", "to", "defaults", "answers", "dry-run", "accept-moved-tag"])
                        .help("Finish an update that stopped on conflicts, once they are resolved"),
                )
                .arg(
                    Arg::new("abort")
                        .long("abort")
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all(["continue", "status", "handoff", "to", "defaults", "answers", "dry-run", "accept-moved-tag"])
                        .help("Undo an update that stopped on conflicts: put back the tree it started from"),
                )
                .arg(
                    Arg::new("status")
                        .long("status")
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all(["continue", "abort", "handoff", "to", "defaults", "answers", "dry-run", "accept-moved-tag"])
                        .help("Say what is left of an update that stopped on conflicts"),
                )
                .arg(
                    Arg::new("handoff")
                        .long("handoff")
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all(["continue", "abort", "status", "to", "defaults", "answers", "dry-run", "accept-moved-tag"])
                        .help("Write the brief of an agent for an update that stopped on conflicts: .codebase/update/GUIDE.md and the three versions of every conflict"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .requires("status")
                        .help("With --status: print JSON (codebase-update-status/1)"),
                )
                .arg(today_arg()),
        )
        .subcommand(
            Command::new("check-update")
                .about("Say whether newer versions of the layers are available; change nothing")
                .after_help("Exit codes: 0 up to date, 10 a minor or patch update is available, 11 a breaking update is available, 2 the lock is missing or invalid, 4 git is missing or a source cannot be reached.")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print the answer as JSON (schema codebase-check-update/1)"),
                ),
        )
        .subcommand(
            Command::new("status")
                .about("Describe this repository: where it is, its layers, whether it conforms, its waivers, toolchains and projects; change nothing")
                .after_help("Exit codes: 0 the report was written, whatever its conformance; 2 codebase.toml is missing (CBK-0707); 4 git is missing or this is no git repository (CBK-0708). A contract or lock that is invalid is reported as conformance.status = \"error\", not as an exit code.")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print the report as JSON (schema codebase-status/1)"),
                )
                .arg(
                    Arg::new("latest")
                        .long("latest")
                        .action(ArgAction::SetTrue)
                        .help("Also ask the sources of the layers for their latest version (network for git sources)"),
                )
                .arg(today_arg()),
        )
        .subcommand(
            Command::new("lock")
                .about("Pin the layers that `extends` names in codebase.lock"),
        )
        .subcommand(setup_command("setup").visible_alias("install"))
        .subcommand(exec_command())
        .subcommand(
            Command::new("doctor")
                .about("Say what in the machine would make an install or an exec fail or differ from the lock; change nothing")
                .after_help("Exit codes: 0 no error (warnings included); 1 an error; 2 codebase.toml or codebase.lock is invalid."),
        )
        .subcommand(
            Command::new("tool")
                .about("The tools of the contract: pin, lock and compare versions")
                .subcommand_required(true)
                .subcommand(
                    Command::new("add")
                        .about("Pin a tool in codebase.toml and lock it for the platforms of the contract")
                        .after_help("Exit codes: 0 pinned and locked, or nothing to do; 1 refused, or a download or checksum failed (nothing is written); 2 codebase.toml or codebase.lock is invalid; 4 the network or the tool store failed.")
                        .arg(
                            Arg::new("tool")
                                .value_name("NAME@VERSION")
                                .required(true)
                                .help("The tool and an exact version, or `latest`: the newest release of the source of the tool's versions, whatever the source (GitHub releases, a JSON index or git tags)"),
                        )
                        .arg(github_api_arg()),
                )
                .subcommand(
                    Command::new("outdated")
                        .about("Say which tools of the contract have a newer release; change nothing")
                        .after_help("Exit codes: 0 every pin checked is the latest release; 10 a latest release differs from its pin; 1, 2 or 4 a tool could not be checked (as `tool add`).")
                        .arg(github_api_arg()),
                ),
        )
        .subcommand(
            Command::new("plan")
                .about("Print the tasks the targets need, in the order they can run; runs nothing")
                .after_help("Targets: `name` (every project that has the task), `project#name`, `selector#name`, or the name of a workflow (`[workflows.<name>] steps`), which stands for its steps.\n--affected --base <rev>: only the tasks the change from the merge base of <rev> and HEAD to the working tree can reach, and the tasks they need (docs/plan.md, \"Affected tasks\").\nExit codes: 0 the plan; 1 a cycle, a task or a project that does not exist, a target or a step that selects nothing, a matrix of more than 256 instances or with none; 2 codebase.toml is invalid, a `when` that cannot be evaluated, a usage error, or --base names no commit (CBK-0702); 4 no git repository, a shallow clone without the base or its merge base (CBK-0701), unrelated histories (CBK-0703), a change git cannot read (CBK-0704).")
                .arg(
                    Arg::new("targets")
                        .value_name("TARGET")
                        .required(true)
                        .num_args(1..)
                        .help("`name`, `project#name`, `selector#name` or a workflow"),
                )
                .arg(
                    Arg::new("format")
                        .long("format")
                        .value_name("FORMAT")
                        .value_parser(["text", "json"])
                        .default_value("text")
                        .help("text (one line per task with what it needs) or json (codebase-plan/1)"),
                )
                .arg(
                    Arg::new("platform")
                        .long("platform")
                        .value_name("ID")
                        .value_parser(setup::platform_ids())
                        .help("The platform the `matrix` and `when` of the steps see instead of the machine's"),
                )
                .args(affected_args()),
        )
        .subcommand(
            Command::new("capabilities")
                .about("List the capabilities each project requires and the engine each one resolves to; installs and runs nothing (docs/capabilities.md)")
                .after_help("Exit codes: 0 the table; 1 --project names no project; 2 codebase.toml, or a capability or engine file of a layer, is invalid (CBK-0650 to CBK-0655); 4 no git repository or no clock.")
                .arg(
                    Arg::new("project")
                        .long("project")
                        .value_name("ID")
                        .help("Only this project (its path, `.` for the root)"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print codebase-capabilities/1 instead of the table"),
                )
                .arg(today_arg()),
        )
        .subcommand(
            Command::new("cache")
                .about("The local task cache: `cache gc` collects the store (docs/cache.md)")
                .subcommand_required(true)
                .subcommand(
                    Command::new("gc")
                        .about("Remove the least recently used records of the task cache until the store fits its limit, then every blob no record reaches")
                        .after_help("The limit is --max, else `[cache] max_size` of $CODEBASE_HOME/config.toml, else 10GiB. It waits up to 10 minutes for the runs that hold the store (CBK-0610); `--max 0` empties the store; `cache/releases/` is never touched.\nExit codes: 0 done; 1 a name could not be removed; 2 a usage error or an unreadable config.toml (CBK-0537); 4 the store cannot be used (CBK-0605) or is held (CBK-0610).")
                        .arg(
                            Arg::new("max")
                                .long("max")
                                .value_name("SIZE")
                                .allow_hyphen_values(true)
                                .value_parser(parse_cache_size)
                                .help("The most the store may hold: digits and a unit (`10GiB`, `512MB`), or `0`"),
                        ),
                )
                .subcommand(
                    Command::new("verify")
                        .about("Re-run a sample of the tasks that have a record, without the cache and in a copy of the working tree, and say whether they make what their record says")
                        .after_help("The tasks are those of the targets (the whole plan when none is given) that have a key and a usable record, taken by key, `--sample` of them (10). Each runs in a temporary copy of the working tree against an empty store of its own; the exit status and the output tree (bytes, executable bits, links) are compared with the record, the logs are not. The working tree, `.git` and the store are only read. The copy is removed at the end and on Ctrl-C. `--fix` removes the records proven wrong.\nExit codes: 0 every task verified is reproducible, or there was nothing to verify; 1 a task is not reproducible (CBK-0611); 2 a usage error or an invalid contract; 4 the store cannot be used or the plan cannot be made; 130 interrupted.")
                        .arg(
                            Arg::new("sample")
                                .long("sample")
                                .value_name("N")
                                .value_parser(clap::value_parser!(u32).range(1..))
                                .default_value("10")
                                .help("How many tasks to re-run, taken by key"),
                        )
                        .arg(
                            Arg::new("fix")
                                .long("fix")
                                .action(ArgAction::SetTrue)
                                .help("Remove the records of the tasks that are not reproducible"),
                        )
                        .arg(
                            Arg::new("targets")
                                .value_name("TARGET")
                                .num_args(0..)
                                .help("Tasks or projects to verify; the whole plan when none"),
                        ),
                )
                .subcommand(
                    Command::new("stats")
                        .about("Print the size of the task cache and what the runs of the last 30 days did with it, in total and per worktree")
                        .after_help("Reads the counters each run with the cache writes in `cache/stats/`; writes nothing. `--format json` is `codebase-cache-stats/1` (schema/codebase-cache-stats-1.json). A counter file that cannot be read is counted and skipped.\nExit codes: 0 printed (also when there is no store); 2 a usage error or an unreadable config.toml (CBK-0537); 4 the store cannot be used (CBK-0605) or is held (CBK-0610).")
                        .arg(
                            Arg::new("format")
                                .long("format")
                                .value_name("FORMAT")
                                .value_parser(["text", "json"])
                                .default_value("text"),
                        ),
                ),
        )
        .subcommand(
            Command::new("explain")
                .about("Explain what Codebase decides: `explain hash` prints the key of each task, `explain engine` the engine and config of a capability")
                .subcommand_required(true)
                .subcommand(
                    Command::new("hash")
                        .about("Print the key of each task the targets need, every component of it with its digest, and what the key leaves out; runs nothing, writes nothing")
                        .after_help("The key is the task key, schema 1 (docs/cache.md). A task with no key says why (CBK-0600, CBK-0601, CBK-0603, CBK-0604); an input that matches no file is a warning (CBK-0602). With --platform the keys of another platform can be compared byte for byte, on any system. `codebase run --cache` uses these keys.\nExit codes: 0 printed; 1 a plan error (a cycle, a task or a project that does not exist, a target that selects nothing); 2 codebase.toml is invalid, a usage error, or --base names no commit (CBK-0702); 4 no git repository, a tool that is not installed, a shallow clone without the base (CBK-0701).")
                        .arg(
                            Arg::new("targets")
                                .value_name("TARGET")
                                .required(true)
                                .num_args(1..)
                                .help("`name`, `project#name`, `selector#name` or a workflow, as `codebase plan` takes them"),
                        )
                        .arg(
                            Arg::new("format")
                                .long("format")
                                .value_name("FORMAT")
                                .value_parser(["text", "json"])
                                .default_value("text")
                                .help("text or json (codebase-key/1)"),
                        )
                        .arg(
                            Arg::new("platform")
                                .long("platform")
                                .value_name("ID")
                                .value_parser(setup::platform_ids())
                                .help("The platform the keys are made for, instead of the machine's"),
                        )
                        .args(affected_args()),
                )
                .subcommand(
                    Command::new("engine")
                        .about("Print, for each project that requires the capability, the engine and the pin of its tool, the command, the settings translated and the native ones, and the rendered config with its digest; runs nothing, writes nothing")
                        .after_help("The settings of the capability are rendered into the engine's own config under `.codebase/engines/<engine>/<digest>/` when `codebase run` starts (docs/capabilities.md); this command renders them in memory and says what they became. A tool config file of the tree that the rendered config makes the tool ignore is listed as `ignored`. `--format json` is codebase-explain-engine/1.\nExit codes: 0 printed; 1 a project that does not exist, or settings that cannot be rendered (CBK-0663, CBK-0665 to CBK-0668); 2 codebase.toml is invalid or the capability is defined by no layer (CBK-0650); 4 no git repository or no clock.")
                        .arg(
                            Arg::new("capability")
                                .value_name("CAPABILITY")
                                .required(true)
                                .help("The capability, as a layer defines it: `format`"),
                        )
                        .arg(
                            Arg::new("projects")
                                .value_name("PROJECT")
                                .num_args(0..)
                                .help("Only these projects (their paths, `.` for the root); every project that requires the capability when none is given"),
                        )
                        .arg(
                            Arg::new("format")
                                .long("format")
                                .value_name("FORMAT")
                                .value_parser(["text", "json"])
                                .default_value("text")
                                .help("text or json (codebase-explain-engine/1)"),
                        ),
                ),
        )
        .subcommand(run_command())
        .subcommand(
            Command::new("workspace")
                .about("Print the workspace model: projects, kinds and edges")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print the model as JSON (schema codebase-workspace/1)"),
                ),
        )
}

/// `codebase setup`, also called `codebase install`.
fn setup_command(name: &'static str) -> Command {
    Command::new(name)
        .about("Install every tool of the contract into the tool store, from codebase.lock")
        .after_help("Exit codes: 0 every tool installed; 1 a tool was refused or failed its verification, or `--frozen` found the lock without it; 2 codebase.toml or codebase.lock is invalid; 4 the network, the tool store or the platform of the machine.")
        .arg(
            Arg::new("frozen")
                .long("frozen")
                .action(ArgAction::SetTrue)
                .help("Never write codebase.lock: a tool or platform it lacks is an error (CI)"),
        )
        .arg(
            Arg::new("offline")
                .long("offline")
                .action(ArgAction::SetTrue)
                .help("No network: install from the kept downloads only (also CODEBASE_OFFLINE=1)"),
        )
        .arg(
            Arg::new("platform")
                .long("platform")
                .value_name("ID")
                .value_parser(setup::platform_ids())
                .help("Install for this platform instead of the machine's (for caches)"),
        )
}

/// `codebase exec`.
fn exec_command() -> Command {
    Command::new("exec")
        .about("Run a command with the tools of the contract first on its PATH")
        .after_help("Exit codes: the command's own exit code; 1 the command was stopped by a signal; 2 codebase.toml or codebase.lock is invalid; 4 a tool is not installed or not the lock's, or the command cannot be found or started.")
        .arg(
            Arg::new("strict")
                .long("strict")
                .action(ArgAction::SetTrue)
                .help("PATH is the tools then the system directories only, and the environment is reduced to an allowlist"),
        )
        .arg(
            Arg::new("platform")
                .long("platform")
                .value_name("ID")
                .value_parser(setup::platform_ids())
                .help("Use the tools installed for this platform instead of the machine's"),
        )
        .arg(
            Arg::new("print-identity")
                .long("print-identity")
                .action(ArgAction::SetTrue)
                .help("Print the toolchain identity (the tools on PATH, the native pins) and its hash; run nothing"),
        )
        .arg(
            Arg::new("command")
                .value_name("COMMAND")
                .num_args(1..)
                .required_unless_present("print-identity")
                .trailing_var_arg(true)
                .allow_hyphen_values(true)
                .value_parser(clap::value_parser!(std::ffi::OsString))
                .help("The command and its arguments, after `--`"),
        )
}

/// `codebase run`.
fn run_command() -> Command {
    Command::new("run")
        .about("Run the tasks the targets need, in the order of the plan, in parallel, with a strict environment")
        .after_help("Targets: as `codebase plan` reads them, workflows included; the built-in step `codebase:check` runs this binary's `codebase check` with the environment of `codebase run`.\n--affected --base <rev>: runs the plan of `codebase plan --affected --base <rev>`: the affected tasks and the tasks they need.\nExit codes: 0 every task succeeded (a flaky one too); 1 a task failed, timed out or was skipped, or the plan has an error; 2 codebase.toml is invalid, or a usage error, or --base names no commit (CBK-0702); 4 the environment (a tool not installed, a command not found, a shallow clone without the base: CBK-0701, CBK-0703, CBK-0704); 130 interrupted.")
        .arg(
            Arg::new("targets")
                .value_name("TARGET")
                .required(true)
                .num_args(1..)
                .help("`name`, `project#name`, `selector#name` or a workflow"),
        )
        .arg(
            Arg::new("jobs")
                .long("jobs")
                .value_name("N")
                .value_parser(clap::value_parser!(u32).range(1..))
                .help("How many slots tasks share (default: the number of CPUs)"),
        )
        .arg(
            Arg::new("continue")
                .long("continue")
                .action(ArgAction::SetTrue)
                .conflicts_with("fail-fast")
                .help("After a failure, still run every task that does not depend on it"),
        )
        .arg(
            Arg::new("fail-fast")
                .long("fail-fast")
                .action(ArgAction::SetTrue)
                .help("After a failure, terminate the running tasks"),
        )
        .arg(
            Arg::new("kill-grace")
                .long("kill-grace")
                .value_name("DURATION")
                .default_value("10s")
                .value_parser(parse_duration)
                .help("The time between a termination request and the kill (500ms, 10s, 1m)"),
        )
        .arg(
            Arg::new("platform")
                .long("platform")
                .value_name("ID")
                .value_parser(setup::platform_ids())
                .help("Use the tools installed for this platform instead of the machine's"),
        )
        .args(affected_args())
        .arg(
            Arg::new("observe")
                .long("observe")
                .action(ArgAction::SetTrue)
                .help("Report the files each task wrote outside its declared outputs (docs/observe.md); the tasks run one at a time, and the exit code is unchanged"),
        )
        .arg(
            Arg::new("observe-report")
                .long("observe-report")
                .value_name("FILE")
                .requires("observe")
                .value_parser(clap::value_parser!(std::path::PathBuf))
                .help("With --observe: also write the report as JSON (codebase-observe/1) to FILE, after the last task"),
        )
        .arg(
            Arg::new("cache")
                .long("cache")
                .action(ArgAction::SetTrue)
                .conflicts_with("no-cache")
                .help("Use the local task cache for this run even if `[cache] enabled = false` in $CODEBASE_HOME/config.toml (it is on by default, docs/cache.md); a repository that turns it off still wins"),
        )
        .arg(
            Arg::new("no-cache")
                .long("no-cache")
                .action(ArgAction::SetTrue)
                .help("Do not use the task cache for this run (it is on by default, docs/cache.md), whatever `[cache] enabled` says in $CODEBASE_HOME/config.toml"),
        )
        .arg(
            Arg::new("no-remote")
                .long("no-remote")
                .action(ArgAction::SetTrue)
                .help("Do not use the remote cache for this run, whatever `[remote]` says in $CODEBASE_HOME/config.toml (docs/remote-cache.md)"),
        )
        .arg(
            Arg::new("cache-home")
                .long("cache-home")
                .value_name("DIR")
                .value_parser(clap::value_parser!(std::path::PathBuf))
                .requires("cache")
                .hide(true)
                .help("Internal: the home whose `cache/` is the store of this run; `cache verify` re-runs a task against an empty one"),
        )
        .arg(
            Arg::new("summarize")
                .long("summarize")
                .action(ArgAction::SetTrue)
                .conflicts_with("no-cache")
                .help("With the task cache: after the summary, one line for each task that missed or was not cached, saying why (docs/cache.md)"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .value_name("FILE")
                .value_parser(clap::value_parser!(std::path::PathBuf))
                .help("Also write the run as JSON (codebase-run/1) to FILE, once it has started"),
        )
        .arg(
            Arg::new("annotate")
                .long("annotate")
                .value_name("FORMAT")
                .value_parser(["github"])
                .help("After the summary, print the flaky tasks and tests as annotations: github (workflow commands)"),
        )
        .arg(
            Arg::new("plain")
                .long("plain")
                .action(ArgAction::SetTrue)
                .help("Never redraw the steps of a workflow in place: one line when a step starts and when it ends (docs/run.md)"),
        )
        .arg(
            Arg::new("report-md")
                .long("report-md")
                .value_name("FILE")
                .value_parser(clap::value_parser!(std::path::PathBuf))
                .help("Append the final block of a workflow run as Markdown to FILE, for the step summary of GitHub Actions (docs/run.md)"),
        )
        .arg(
            Arg::new("checks")
                .long("checks")
                .value_name("FORGE")
                .value_parser(["github"])
                .help("Post one completed check run per step of a workflow run to the GitHub Checks API (GITHUB_TOKEN; docs/ci.md)"),
        )
}

/// `--affected` and `--base <rev>` of `plan` and `run` (MIS-0039): each requires the other, a
/// usage error (exit 2) otherwise.
fn affected_args() -> [Arg; 2] {
    [
        Arg::new("affected")
            .long("affected")
            .action(ArgAction::SetTrue)
            .requires("base")
            .help("Keep the tasks the change since --base can reach (inputs, manifests, lockfiles, dependency projects, definitions, needs), with the tasks they need; the working tree counts"),
        Arg::new("base")
            .long("base")
            .value_name("REV")
            .requires("affected")
            .help("With --affected: the revision to compare with, through its merge base with HEAD (a sha, a branch, origin/main, a tag)"),
    ]
}

fn parse_duration(text: &str) -> Result<u64, String> {
    codebase_run::parse_duration(text)
        .ok_or_else(|| format!("`{text}` is not a duration, write it as 500ms, 10s, 5m or 1h"))
}

/// `--github-api URL`: the base URL of the releases API, over `CODEBASE_GITHUB_API`.
fn github_api_arg() -> Arg {
    Arg::new("github-api")
        .long("github-api")
        .value_name("URL")
        .help("The base URL of the GitHub releases API (default: CODEBASE_GITHUB_API, else https://api.github.com)")
}

/// `--today YYYY-MM-DD`: the date the run uses for waivers and `becomes_error`, for tests and
/// for reproducing a result; the system clock when absent.
fn today_arg() -> Arg {
    Arg::new("today")
        .long("today")
        .value_name("DATE")
        .value_parser(parse_date)
        .hide(true)
}

fn parse_date(text: &str) -> Result<Date, String> {
    Date::parse(text).ok_or_else(|| format!("`{text}` is not a date, write it YYYY-MM-DD"))
}

fn format_of(matches: &ArgMatches) -> check::Format {
    match matches.get_one::<String>("format").map(String::as_str) {
        Some("json") => check::Format::Json,
        Some("sarif") => check::Format::Sarif,
        Some("github") => check::Format::Github,
        Some(_) | None => check::Format::Text,
    }
}

/// `--annotate` and `--sarif-category` of `codebase check` (MIS-0040): a usage error (exit 2)
/// when they do not go with `--format`. The workflow commands of the fallback go to standard
/// output, the one stream the runner reads them on (F4 of
/// `research/github-reporting-limits.md`), so `--annotate github` takes the text form only.
fn ci_of(matches: &ArgMatches) -> Result<check::Ci, ExitCode> {
    let annotate = matches.get_one::<String>("annotate").is_some();
    let sarif_category = matches.get_one::<String>("sarif-category").cloned();
    let format = matches
        .get_one::<String>("format")
        .map_or("text", String::as_str);
    if annotate && format != "text" {
        eprintln!(
            "error[{}]: `--annotate github` cannot go with `--format {format}`: the workflow commands of its fallback are printed on standard output, where the runner reads them\n   = fix: run `codebase check --annotate github` with the text form, and the `--format {format}` output in a step of its own\n   = docs: docs/ci.md",
            codebase_github::codes::USAGE
        );
        return Err(ExitCode::from(EXIT_INVALID));
    }
    if sarif_category.is_some() && format != "sarif" {
        eprintln!(
            "error[{}]: `--sarif-category` goes with `--format sarif` only\n   = fix: add `--format sarif`, or remove `--sarif-category`\n   = docs: docs/ci.md",
            codebase_report::codes::SARIF_CATEGORY
        );
        return Err(ExitCode::from(EXIT_INVALID));
    }
    // Checked here, not by a clap value parser: clap is built without `error-context` and would
    // replace the message (and its code) with a generic one.
    if let Some(category) = &sarif_category
        && let Err(message) = codebase_report::sarif_category(category)
    {
        eprintln!("error{message}");
        return Err(ExitCode::from(EXIT_INVALID));
    }
    Ok(check::Ci {
        annotate,
        sarif_category,
    })
}

fn report(file: &str, source: &str, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        eprintln!("{}", diagnostic.render(file, source));
    }
    if diagnostics.len() > 1 {
        eprintln!("error: {} problems in the contract", diagnostics.len());
    }
}

/// `codebase check --contract [FILE]`: exit 0 when the contract is valid, 2 when it is not.
fn check_contract(matches: &ArgMatches) -> ExitCode {
    let file = matches
        .get_one::<String>("file")
        .map_or("codebase.toml", String::as_str);
    let source = match fs::read_to_string(file) {
        Ok(source) => source,
        Err(error) => {
            let diagnostic = Diagnostic::new(
                codes::UNREADABLE,
                format!("cannot read `{file}`: {error}"),
                "the contract is read from this file",
                "pass the path of a codebase.toml, or run the command at the root of the repository",
                None,
            );
            report(file, "", &[diagnostic]);
            return ExitCode::from(EXIT_INVALID);
        }
    };
    // The `when` and `project` problems of the steps that need the CEL engine and the selector
    // reader: the syntax is checked in this text alone, the names of `env` only when the text
    // has no `extends` (a layer may declare them: they are found where the contract is merged).
    let extra = |contract: &codebase_contract::Contract| {
        codebase_plan::when_problems(contract, contract.extends.is_empty())
    };
    let today = matches
        .get_one::<Date>("today")
        .copied()
        .or_else(check::system_today);
    let result = parse_with(&source, today, &extra);
    match result {
        Ok(contract) => {
            println!("{file}: contract ok (schema {})", contract.schema);
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            report(file, &source, &diagnostics);
            ExitCode::from(EXIT_INVALID)
        }
    }
}

fn main() -> ExitCode {
    let matches = command().get_matches();
    match matches.subcommand() {
        Some(("check", check_matches)) if check_matches.get_flag("contract") => {
            check_contract(check_matches)
        }
        Some(("check", check_matches)) => match ci_of(check_matches) {
            Ok(ci) => check::run_ci(
                &check::Options {
                    strict: check_matches.get_flag("strict"),
                    staged: check_matches.get_flag("staged"),
                    delegates: check_matches.get_flag("delegates"),
                    format: format_of(check_matches),
                    today: check_matches.get_one::<Date>("today").copied(),
                },
                &ci,
            ),
            Err(code) => code,
        },
        Some(("rules", rules_matches)) => match rules_matches.subcommand() {
            Some(("test", test_matches)) => rules_test::run(
                test_matches
                    .get_one::<String>("dir")
                    .map_or(".", String::as_str),
                test_matches.get_flag("skip-missing-tools"),
            ),
            Some(_) | None => ExitCode::from(2),
        },
        Some(("commit-msg", commit_matches)) => check::commit_message(
            commit_matches
                .get_one::<String>("file")
                .map_or("", String::as_str),
            format_of(commit_matches),
            commit_matches.get_one::<Date>("today").copied(),
        ),
        Some(("hook", hook_matches)) => match hook_matches.subcommand() {
            Some(("run", run_matches)) => hooks::run(
                run_matches
                    .get_one::<String>("event")
                    .map_or("", String::as_str),
                &run_matches
                    .get_many::<String>("args")
                    .map(|values| values.cloned().collect::<Vec<_>>())
                    .unwrap_or_default(),
                &hooks::RunOptions {
                    cache: run_matches.get_flag("no-cache").then_some(false),
                    json: run_matches.get_one::<std::path::PathBuf>("json").cloned(),
                },
            ),
            Some(("exec", exec_matches)) => exec_matches
                .get_one::<String>("digest")
                .map_or(ExitCode::from(2), |digest| hooks::exec(digest)),
            Some(_) | None => ExitCode::from(2),
        },
        Some(("hooks", hooks_matches)) => match hooks_matches.subcommand() {
            Some(("install", install_matches)) => hooks::install(&hooks::InstallOptions {
                mode: if install_matches
                    .get_one::<String>("mode")
                    .is_some_and(|mode| mode == "chain")
                {
                    hooks::Mode::Chain
                } else {
                    hooks::Mode::Refuse
                },
                force: install_matches.get_flag("force"),
            }),
            Some(("uninstall", _)) => hooks::uninstall(),
            Some(("status", status_matches)) => hooks::status(status_matches.get_flag("json")),
            Some(_) | None => ExitCode::from(2),
        },
        Some(("new", new_matches)) => scaffold::new(&scaffold::NewOptions {
            dir: new_matches
                .get_one::<String>("dir")
                .cloned()
                .unwrap_or_default(),
            shape: new_matches.get_one::<String>("shape").cloned(),
            policy: new_matches.get_one::<String>("policy").cloned(),
            layers: new_matches
                .get_many::<String>("layer")
                .map(|values| values.cloned().collect())
                .unwrap_or_default(),
            defaults: new_matches.get_flag("defaults"),
            answers: new_matches.get_one::<String>("answers").cloned(),
            into_existing: new_matches.get_flag("into-existing"),
            today: new_matches.get_one::<Date>("today").copied(),
        }),
        Some(("add", add_matches)) => scaffold::add(&scaffold::AddOptions {
            kind: add_matches
                .get_one::<String>("kind")
                .cloned()
                .unwrap_or_default(),
            name: add_matches
                .get_one::<String>("name")
                .cloned()
                .unwrap_or_default(),
            lang: add_matches.get_one::<String>("lang").cloned(),
            set: add_matches
                .get_many::<String>("set")
                .map(|values| values.cloned().collect())
                .unwrap_or_default(),
            accept_moved_tag: add_matches.get_flag("accept-moved-tag"),
        }),
        Some(("update", update_matches)) if update_matches.get_flag("continue") => {
            pending::finish(update_matches.get_one::<Date>("today").copied())
        }
        Some(("update", update_matches)) if update_matches.get_flag("abort") => pending::abort(),
        Some(("update", update_matches)) if update_matches.get_flag("handoff") => {
            pending::handoff()
        }
        Some(("update", update_matches)) if update_matches.get_flag("status") => {
            pending::status(update_matches.get_flag("json"))
        }
        Some(("update", update_matches)) => update::run(&update::Options {
            to: update_matches
                .get_many::<String>("to")
                .map(|values| values.cloned().collect())
                .unwrap_or_default(),
            defaults: update_matches.get_flag("defaults"),
            answers: update_matches.get_one::<String>("answers").cloned(),
            dry_run: update_matches.get_flag("dry-run"),
            conflict: match update_matches
                .get_one::<String>("conflict")
                .map(String::as_str)
            {
                Some("rej") => ConflictStyle::Rej,
                Some("ours") => ConflictStyle::Ours,
                Some("theirs") => ConflictStyle::Theirs,
                Some(_) | None => ConflictStyle::Markers,
            },
            accept_moved_tag: update_matches.get_flag("accept-moved-tag"),
            today: update_matches.get_one::<Date>("today").copied(),
        }),
        Some(("check-update", check_matches)) => check_update::run(check_matches.get_flag("json")),
        Some(("status", status_matches)) => status::run(&status::Options {
            json: status_matches.get_flag("json"),
            latest: status_matches.get_flag("latest"),
            today: status_matches.get_one::<Date>("today").copied(),
        }),
        Some(("lock", _)) => extends::lock(),
        Some(("setup", setup_matches)) => setup::run(&setup::Options {
            frozen: setup_matches.get_flag("frozen"),
            offline: setup_matches.get_flag("offline"),
            platform: setup_matches
                .get_one::<String>("platform")
                .and_then(|id| codebase_tools::Platform::from_id(id)),
        }),
        Some(("exec", exec_matches)) => exec::run(&exec::Options {
            strict: exec_matches.get_flag("strict"),
            print_identity: exec_matches.get_flag("print-identity"),
            platform: exec_matches
                .get_one::<String>("platform")
                .and_then(|id| codebase_tools::Platform::from_id(id)),
            command: exec_matches
                .get_many::<std::ffi::OsString>("command")
                .map(|values| values.cloned().collect())
                .unwrap_or_default(),
        }),
        Some(("doctor", _)) => doctor::run(),
        Some(("tool", tool_matches)) => match tool_matches.subcommand() {
            Some(("add", add_matches)) => tool_add::run(&tool_add::Options {
                tool: add_matches
                    .get_one::<String>("tool")
                    .cloned()
                    .unwrap_or_default(),
                github_api: add_matches.get_one::<String>("github-api").cloned(),
            }),
            Some(("outdated", outdated_matches)) => tool_outdated::run(&tool_outdated::Options {
                github_api: outdated_matches.get_one::<String>("github-api").cloned(),
            }),
            Some(_) | None => ExitCode::from(2),
        },
        Some(("capabilities", matches)) => capabilities::run(
            matches.get_one::<String>("project").map(String::as_str),
            matches.get_flag("json"),
            matches.get_one::<Date>("today").copied(),
        ),
        Some(("plan", plan_matches)) => {
            let targets: Vec<&str> = plan_matches
                .get_many::<String>("targets")
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect();
            let format = match plan_matches.get_one::<String>("format").map(String::as_str) {
                Some("json") => plan::Format::Json,
                Some(_) | None => plan::Format::Text,
            };
            plan::run(
                &targets,
                plan_matches.get_one::<String>("base").map(String::as_str),
                plan_matches
                    .get_one::<String>("platform")
                    .and_then(|id| codebase_tools::Platform::from_id(id)),
                format,
            )
        }
        Some(("run", run_matches))
            if run_matches.get_flag("observe")
                && run_matches
                    .get_one::<u32>("jobs")
                    .is_some_and(|jobs| *jobs > 1) =>
        {
            print::stderr(
                "error: --observe runs one task at a time: --jobs above 1 cannot be given with it\n",
            );
            ExitCode::from(workspace::EXIT_CONTRACT)
        }
        Some(("run", run_matches)) => run::run(&run::Options {
            targets: run_matches
                .get_many::<String>("targets")
                .into_iter()
                .flatten()
                .cloned()
                .collect(),
            jobs: run_matches.get_one::<u32>("jobs").copied(),
            on_failure: if run_matches.get_flag("continue") {
                codebase_run::OnFailure::Continue
            } else if run_matches.get_flag("fail-fast") {
                codebase_run::OnFailure::FailFast
            } else {
                codebase_run::OnFailure::Stop
            },
            kill_grace: run_matches
                .get_one::<u64>("kill-grace")
                .copied()
                .unwrap_or(10_000),
            platform: run_matches
                .get_one::<String>("platform")
                .and_then(|id| codebase_tools::Platform::from_id(id)),
            base: run_matches.get_one::<String>("base").cloned(),
            observe: run_matches.get_flag("observe"),
            cache: if run_matches.get_flag("cache") {
                Some(true)
            } else if run_matches.get_flag("no-cache") {
                Some(false)
            } else {
                None
            },
            no_remote: run_matches.get_flag("no-remote"),
            summarize: run_matches.get_flag("summarize"),
            cache_home: run_matches
                .get_one::<std::path::PathBuf>("cache-home")
                .cloned(),
            observe_report: run_matches
                .get_one::<std::path::PathBuf>("observe-report")
                .cloned(),
            json: run_matches.get_one::<std::path::PathBuf>("json").cloned(),
            annotate: run_matches.contains_id("annotate"),
            plain: run_matches.get_flag("plain"),
            report_md: run_matches
                .get_one::<std::path::PathBuf>("report-md")
                .cloned(),
            checks: run_matches.contains_id("checks"),
        }),
        Some(("cache", cache_matches)) => match cache_matches.subcommand() {
            Some(("gc", gc_matches)) => cache::command::gc(&cache::command::GcOptions {
                max: gc_matches.get_one::<u64>("max").copied(),
            }),
            Some(("verify", verify_matches)) => {
                cache::verify::verify(&cache::verify::VerifyOptions {
                    sample: verify_matches
                        .get_one::<u32>("sample")
                        .map_or(10, |n| usize::try_from(*n).unwrap_or(usize::MAX)),
                    targets: verify_matches
                        .get_many::<String>("targets")
                        .into_iter()
                        .flatten()
                        .cloned()
                        .collect(),
                    fix: verify_matches.get_flag("fix"),
                })
            }
            Some(("stats", stats_matches)) => {
                cache::command::stats(&cache::command::StatsOptions {
                    json: stats_matches
                        .get_one::<String>("format")
                        .is_some_and(|format| format == "json"),
                })
            }
            Some(_) | None => ExitCode::from(2),
        },
        Some(("explain", explain_matches)) => match explain_matches.subcommand() {
            Some(("hash", hash_matches)) => {
                let targets: Vec<&str> = hash_matches
                    .get_many::<String>("targets")
                    .into_iter()
                    .flatten()
                    .map(String::as_str)
                    .collect();
                explain::run(&explain::Options {
                    targets: &targets,
                    affected: hash_matches.get_one::<String>("base").map(String::as_str),
                    platform: hash_matches
                        .get_one::<String>("platform")
                        .and_then(|id| codebase_tools::Platform::from_id(id)),
                    format: match hash_matches.get_one::<String>("format").map(String::as_str) {
                        Some("json") => plan::Format::Json,
                        Some(_) | None => plan::Format::Text,
                    },
                })
            }
            Some(("engine", engine_matches)) => {
                let projects: Vec<&str> = engine_matches
                    .get_many::<String>("projects")
                    .into_iter()
                    .flatten()
                    .map(String::as_str)
                    .collect();
                explain_engine::run(
                    &explain_engine::Options {
                        capability: engine_matches
                            .get_one::<String>("capability")
                            .map_or("", String::as_str),
                        projects: &projects,
                        format: match engine_matches
                            .get_one::<String>("format")
                            .map(String::as_str)
                        {
                            Some("json") => plan::Format::Json,
                            Some(_) | None => plan::Format::Text,
                        },
                    },
                    None,
                )
            }
            Some(_) | None => ExitCode::from(2),
        },
        Some(("workspace", workspace_matches)) => {
            workspace::run(workspace_matches.get_flag("json"))
        }
        Some(_) | None => {
            println!("codebase {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
    }
}

/// A size for `--max`: digits and a unit, or `0`.
fn parse_cache_size(text: &str) -> Result<u64, String> {
    codebase_cache::size::parse(text).ok_or_else(|| {
        "write a size as digits with no leading zero and a unit, `B`, `KB`, `MB`, `GB`, `TB`, `KiB`, `MiB`, `GiB` or `TiB` (`10GiB`), or `0`".to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::command;

    /// MIS-0034 H5 (NB-0050): the help of `tool add` says `latest` is the newest release of
    /// the tool's source of versions, whatever the source; before MIS-0034 it named GitHub
    /// releases only. (The binary is built without clap's `help` feature, so the text is read
    /// from the command, not from `--help`.)
    #[test]
    fn the_help_of_tool_add_says_latest_is_for_every_source() {
        let command = command();
        let help = command
            .find_subcommand("tool")
            .and_then(|tool| tool.find_subcommand("add"))
            .and_then(|add| add.get_arguments().find(|arg| arg.get_id() == "tool"))
            .and_then(|arg| arg.get_help())
            .map(ToString::to_string)
            .unwrap_or_default();
        assert!(
            help.contains("whatever the source (GitHub releases, a JSON index or git tags)"),
            "{help}"
        );
        assert!(
            !help.contains("versions come from GitHub releases"),
            "{help}"
        );
    }
}
