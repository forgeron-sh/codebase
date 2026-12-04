//! The fixture tasks and repositories of the tests of `codebase run` (MIS-0026).
//!
//! A fixture task runs a copy of the running test binary, re-run on its `fixture_tool` test
//! ([`TOOL_ARGS`]), which calls [`act_as_tool`]: it plays the actions of [`ACTIONS`], a list
//! separated by commas that the task sets with a `NAME=value` word before its command. It is a
//! compiled program, so it runs on the three systems with no shell. Its actions print, sleep,
//! exit with a code, write its process id or a file in its working directory, and start a
//! grandchild (another copy, with its own actions) that it does not wait for, fail on its
//! first run only, and copy files (a JUnit report, MIS-0041).
//!
//! A repository is a git repository of npm projects under `packages/`, with a contract the test
//! writes, a store home beside it, and the fixture binary beside it. [`Guard`] kills, when it is
//! dropped (also on a panic), every process whose id a fixture wrote and the `codebase` process
//! itself, so that no test leaves a process behind; [`alive`] lets each test check, and fail,
//! when one remains.
//!
//! Not every test binary that includes this module uses all of it.
#![allow(dead_code)]

use std::error::Error;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub type Test = Result<(), Box<dyn Error>>;

/// The actions of a fixture task.
pub const ACTIONS: &str = "CODEBASE_RUN_FX";

/// The arguments that make a copy of the test binary run its `fixture_tool` test alone; libtest
/// prints an empty line and `running 1 test` first.
pub const TOOL_ARGS: &str = "fixture_tool --exact --nocapture --quiet --test-threads=1";

/// What the fixture task does when it is run as one. Called by the `fixture_tool` test of each
/// test binary that runs fixture tasks.
pub fn act_as_tool() {
    let Some(actions) = std::env::var_os(ACTIONS) else {
        return;
    };
    let actions = actions.to_string_lossy().into_owned();
    for action in actions.split(',') {
        let (verb, rest) = action.split_once(':').unwrap_or((action, ""));
        match verb {
            "out" => println!("{rest}"),
            "err" => eprintln!("{rest}"),
            "partial" => {
                print!("{rest}");
                std::io::stdout().flush().ok();
            }
            // ESC, BEL, a carriage return and a tab in one line.
            "control" => println!("a\u{1b}[31mred\u{7}\rb\tc"),
            "sleep" => std::thread::sleep(Duration::from_millis(rest.parse().unwrap_or(0))),
            "pid" => {
                fs::write(rest, std::process::id().to_string()).ok();
            }
            "write" => {
                fs::write(rest, "written\n").ok();
            }
            "env" => {
                let mut names: Vec<String> = std::env::vars_os()
                    .map(|(key, _)| key.to_string_lossy().into_owned())
                    .filter(|key| !key.starts_with('='))
                    .collect();
                names.sort();
                println!("env={}", names.join(","));
                for name in names {
                    if let Some(value) = std::env::var_os(&name) {
                        println!("var {name}={}", value.to_string_lossy());
                    }
                }
            }
            "grandchild" => {
                // `grandchild:<ms>:<file>`: sleeps, then writes the file; its pid in `gc.pid`.
                let (ms, file) = rest.split_once(':').unwrap_or(("0", "late.txt"));
                let exe = std::env::current_exe().unwrap_or_default();
                Command::new(exe)
                    .args(TOOL_ARGS.split(' '))
                    .env(ACTIONS, format!("pid:gc.pid,sleep:{ms},write:{file}"))
                    .spawn()
                    .ok();
            }
            // `fail-once:<file>`: the first run creates the file and exits 1, the next go on.
            "fail-once" => {
                if !Path::new(rest).exists() {
                    fs::write(rest, "failed once\n").ok();
                    std::process::exit(1);
                }
            }
            // `flood:<n>`: n short lines as fast as it can; 0 for ever (until its output closes).
            "flood" => {
                let count: u64 = rest.parse().unwrap_or(0);
                let mut out = std::io::stdout().lock();
                let mut written = 0_u64;
                while count == 0 || written < count {
                    if writeln!(out, "abcdefghij").is_err() {
                        std::process::exit(1);
                    }
                    written += 1;
                }
                out.flush().ok();
            }
            // `flood-err:<n>`: n short lines on the standard error.
            "flood-err" => {
                let count: u64 = rest.parse().unwrap_or(0);
                let mut err = std::io::stderr().lock();
                for _ in 0..count {
                    if writeln!(err, "ERRERRERR").is_err() {
                        std::process::exit(1);
                    }
                }
            }
            // `longs:<n>:<length>:<char>` and `longs-err:...`: n lines of length times char.
            "longs" | "longs-err" => {
                let mut parts = rest.splitn(3, ':');
                let count: u64 = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let length: usize = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let line = format!("{}\n", parts.next().unwrap_or("x").repeat(length));
                let mut sink: Box<dyn Write> = if verb == "longs" {
                    Box::new(std::io::stdout().lock())
                } else {
                    Box::new(std::io::stderr().lock())
                };
                for _ in 0..count {
                    if sink.write_all(line.as_bytes()).is_err() {
                        std::process::exit(1);
                    }
                }
                sink.flush().ok();
            }
            // 65 536 bytes, a pause, then the CR and LF that end that line.
            "cr-split" => {
                let mut out = std::io::stdout().lock();
                out.write_all("a".repeat(65_536).as_bytes()).ok();
                out.flush().ok();
                std::thread::sleep(Duration::from_millis(300));
                out.write_all(b"\r").ok();
                out.flush().ok();
                std::thread::sleep(Duration::from_millis(300));
                out.write_all(b"\n").ok();
                out.flush().ok();
            }
            // `long:<n>:<text>`: one line of n times the text.
            "long" => {
                let (count, text) = rest.split_once(':').unwrap_or(("0", ""));
                println!("{}", text.repeat(count.parse().unwrap_or(0)));
            }
            // `require:<file>`: exits 1 when the file is not there.
            "require" => {
                if !Path::new(rest).exists() {
                    std::process::exit(1);
                }
            }
            // `wait-file:<ms>:<file>`: waits up to ms for the file to appear.
            "wait-file" => {
                let (ms, file) = rest.split_once(':').unwrap_or(("0", ""));
                let start = Instant::now();
                let limit = Duration::from_millis(ms.parse().unwrap_or(0));
                while !Path::new(file).exists() && start.elapsed() < limit {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            // `enter:<max>:<name>:<dir>`: marks `<name>` (`-`: its process id) as running in
            // the directory, counts the running marks, writes `<name>.overlap` when they are
            // more than max, and appends `enter <name> <count>` to `log` there.
            "enter" => {
                let mut parts = rest.splitn(3, ':');
                let max: usize = parts.next().and_then(|n| n.parse().ok()).unwrap_or(1);
                let name = mark_name(parts.next().unwrap_or("-"));
                let dir = Path::new(parts.next().unwrap_or("."));
                fs::write(dir.join(format!("{name}.run")), "").ok();
                let running = fs::read_dir(dir)
                    .map(|entries| {
                        entries
                            .filter_map(Result::ok)
                            .filter(|e| e.file_name().to_string_lossy().ends_with(".run"))
                            .count()
                    })
                    .unwrap_or(0);
                if running > max {
                    fs::write(dir.join(format!("{name}.overlap")), running.to_string()).ok();
                }
                append(&dir.join("log"), &format!("enter {name} {running}"));
            }
            // `leave:<name>:<dir>`: removes the mark of `enter`, appends `leave <name>`.
            "leave" => {
                let (name, dir) = rest.split_once(':').unwrap_or(("-", "."));
                let name = mark_name(name);
                let dir = Path::new(dir);
                append(&dir.join("log"), &format!("leave {name}"));
                fs::remove_file(dir.join(format!("{name}.run"))).ok();
            }
            // `copy:<to>:<from>` (MIS-0041): copies a file, making the directories of `to`;
            // `to` first, since `from` may hold a `:` (a Windows path). `copy-new` copies only
            // when `to` is not there yet.
            "copy" | "copy-new" => {
                let (to, from) = rest.split_once(':').unwrap_or((rest, ""));
                let to = Path::new(to);
                if verb == "copy" || !to.exists() {
                    if let Some(parent) = to.parent() {
                        fs::create_dir_all(parent).ok();
                    }
                    fs::copy(from, to).ok();
                }
            }
            // `copies:<n>:<dir>:<from>`: n copies of a file, `<dir>/r<i>.xml`.
            "copies" => {
                let mut parts = rest.splitn(3, ':');
                let count: usize = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let dir = Path::new(parts.next().unwrap_or("."));
                let from = parts.next().unwrap_or("");
                fs::create_dir_all(dir).ok();
                for index in 0..count {
                    fs::copy(from, dir.join(format!("r{index:03}.xml"))).ok();
                }
            }
            // The actions of the tests of the cache (MIS-0055). `append:<text>:<file>` adds a
            // line to a file (the counter of the runs of a task, outside the repository).
            "append" => {
                let (text, file) = rest.split_once(':').unwrap_or((rest, "counter"));
                append(Path::new(file), text);
            }
            // `put:<path>:<text>` writes a file, making its directories; `putx` also sets its
            // executable bit (Unix); `link:<path>:<target>` makes a symbolic link (Unix);
            // `dir:<path>` makes a directory; `bump:<file>` appends to a file (an input
            // changed by the task itself).
            "put" | "putx" => {
                let (path, text) = rest.split_once(':').unwrap_or((rest, ""));
                let path = Path::new(path);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).ok();
                }
                fs::write(path, format!("{text}\n")).ok();
                #[cfg(unix)]
                if verb == "putx" {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).ok();
                }
            }
            // `put-unless:<marker>:<path>:<text>` is `put`, unless the file `marker` exists (a
            // build tool that leaves an output it thinks is up to date);
            // sets the mode of a file (Unix).
            "put-unless" => {
                let mut parts = rest.splitn(3, ':');
                let marker = parts.next().unwrap_or("");
                let path = Path::new(parts.next().unwrap_or(""));
                let text = parts.next().unwrap_or("");
                if !Path::new(marker).exists() {
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent).ok();
                    }
                    fs::write(path, format!("{text}\n")).ok();
                }
            }
            "link" => {
                let (path, target) = rest.split_once(':').unwrap_or((rest, ""));
                if let Some(parent) = Path::new(path).parent() {
                    fs::create_dir_all(parent).ok();
                }
                #[cfg(unix)]
                std::os::unix::fs::symlink(target, path).ok();
                #[cfg(not(unix))]
                let _ = (path, target);
            }
            "dir" => {
                fs::create_dir_all(rest).ok();
            }
            "bump" => append(Path::new(rest), "changed by the task"),
            "exit" => std::process::exit(rest.parse().unwrap_or(1)),
            // The actions of the tests of `cache verify` (MIS-0056 J4). `clock:<path>` writes the
            // current time, in nanoseconds, to a file (an output that is never the same twice);
            // `exit-if:<code>:<file>` exits with the code when the file is there; `hold-if:<ms>:
            // <file>` waits up to ms while the file is there.
            "clock" => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos());
                if let Some(parent) = Path::new(rest).parent() {
                    fs::create_dir_all(parent).ok();
                }
                fs::write(rest, format!("{now}\n")).ok();
            }
            "exit-if" => {
                let (code, file) = rest.split_once(':').unwrap_or(("1", ""));
                if Path::new(file).exists() {
                    std::process::exit(code.parse().unwrap_or(1));
                }
            }
            "hold-if" => {
                let (ms, file) = rest.split_once(':').unwrap_or(("0", ""));
                let start = Instant::now();
                let limit = Duration::from_millis(ms.parse().unwrap_or(0));
                while Path::new(file).exists() && start.elapsed() < limit {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            _ => {}
        }
    }
    std::process::exit(0);
}

/// The name of a mark: `-` is the process id.
fn mark_name(name: &str) -> String {
    if name == "-" {
        std::process::id().to_string()
    } else {
        name.to_owned()
    }
}

/// Appends a line to a file, in one write.
fn append(file: &Path, line: &str) {
    if let Ok(mut out) = fs::OpenOptions::new().create(true).append(true).open(file) {
        out.write_all(format!("{line}\n").as_bytes()).ok();
    }
}

/// The fixture binary's file name on this system.
pub fn fixture_name() -> &'static str {
    if cfg!(windows) { "fx.exe" } else { "fx" }
}

/// Where the contract of [`RunRepo::new`] names the fixture binary; replaced by its path.
pub const FX: &str = "@FX@";

/// The command of a fixture task: `CODEBASE_RUN_FX='<actions>' '@FX@' <args>`, for a `run`
/// written as a TOML literal string. The actions are quoted: they may hold spaces.
pub fn fx(actions: &str) -> String {
    format!("{ACTIONS}='{actions}' '{FX}' {TOOL_ARGS}")
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A git repository of npm projects (`repo/`), a store home (`home/`) and the fixture binary
/// (`fx`), removed at the end.
pub struct RunRepo {
    pub root: PathBuf,
    pub dir: PathBuf,
    pub home: PathBuf,
    pub fixture: PathBuf,
}

impl RunRepo {
    /// The projects `packages/<name>` for each of `projects`, and `contract` as
    /// `codebase.toml`, committed.
    pub fn new(label: &str, contract: &str, projects: &[&str]) -> Result<Self, Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!(
            "cbr-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            fs::remove_dir_all(&root)?;
        }
        let dir = root.join("repo");
        let home = root.join("home");
        fs::create_dir_all(&dir)?;
        fs::create_dir_all(&home)?;
        let fixture = root.join(fixture_name());
        fs::copy(std::env::current_exe()?, &fixture)?;
        let repo = Self {
            root,
            dir,
            home,
            fixture,
        };
        repo.write(
            "package.json",
            "{\n  \"name\": \"fixture\",\n  \"private\": true,\n  \"workspaces\": [\"packages/*\"]\n}\n",
        )?;
        for project in projects {
            repo.write(
                &format!("packages/{project}/package.json"),
                &format!("{{\n  \"name\": \"{project}\",\n  \"version\": \"1.0.0\"\n}}\n"),
            )?;
        }
        repo.write(
            "codebase.toml",
            &contract.replace(FX, &repo.fixture.to_string_lossy()),
        )?;
        git(&repo.dir, &["init", "-q"])?;
        git(&repo.dir, &["add", "-A"])?;
        git(&repo.dir, &["commit", "-q", "-m", "fixture"])?;
        Ok(repo)
    }

    pub fn write(&self, file: &str, text: &str) -> Test {
        let path = self.dir.join(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
        Ok(())
    }

    /// The file a fixture of project `project` wrote in its directory.
    pub fn project_file(&self, project: &str, file: &str) -> PathBuf {
        self.dir.join("packages").join(project).join(file)
    }

    /// The `codebase` command in the repository, with the store home, the environment of the
    /// test and `env`.
    pub fn command(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
        command
            .args(args)
            .current_dir(&self.dir)
            .env("CODEBASE_HOME", &self.home)
            .env_remove(ACTIONS)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in env {
            command.env(key, value);
        }
        command
    }

    /// Runs `codebase` to its end.
    pub fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output, Box<dyn Error>> {
        Ok(self.command(args, env).output()?)
    }
}

impl Drop for RunRepo {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

fn git(dir: &Path, args: &[&str]) -> Test {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

/// Whether `git` can be started: the tests that need it are skipped otherwise.
pub fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
}

pub fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
}

pub fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

/// The process id written in `file`, once it is there (`None` after `within`).
pub fn pid_in(file: &Path, within: Duration) -> Option<u32> {
    let start = Instant::now();
    loop {
        if let Some(pid) = fs::read_to_string(file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
        {
            return Some(pid);
        }
        if start.elapsed() > within {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether the process `pid` is still running (a zombie is not).
#[cfg(unix)]
pub fn alive(pid: u32) -> bool {
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
        // The state follows the name, which is in parentheses and may hold spaces.
        let state = stat
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().next());
        return state.is_some_and(|state| state != "Z" && state != "X");
    }
    let Some(pid) = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    else {
        return false;
    };
    rustix::process::test_kill_process(pid).is_ok()
}

/// Whether the process `pid` is still running.
#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")))
}

/// Waits up to `within` for `pid` to be gone; true when it is.
pub fn gone(pid: u32, within: Duration) -> bool {
    let start = Instant::now();
    while alive(pid) {
        if start.elapsed() > within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Kills a process unconditionally.
fn kill(pid: u32) {
    #[cfg(unix)]
    if let Some(pid) = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        rustix::process::kill_process(pid, rustix::process::Signal::KILL).ok();
    }
    #[cfg(windows)]
    {
        Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output()
            .ok();
    }
}

/// Kills, when dropped, the `codebase` process and every process whose id is in one of the
/// files, so that a failed test leaves nothing behind.
pub struct Guard {
    child: Option<Child>,
    output: Option<mpsc::Receiver<(Vec<u8>, Vec<u8>)>>,
    pub pid_files: Vec<PathBuf>,
}

impl Guard {
    pub fn new(pid_files: Vec<PathBuf>) -> Self {
        Self {
            child: None,
            output: None,
            pid_files,
        }
    }

    /// Starts `command`, reading its output in the background.
    pub fn spawn(&mut self, command: &mut Command) -> Test {
        let mut child = command.spawn()?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let read = |pipe: Option<&mut dyn Read>| {
                let mut bytes = Vec::new();
                if let Some(pipe) = pipe {
                    pipe.read_to_end(&mut bytes).ok();
                }
                bytes
            };
            let mut stdout = stdout;
            let mut stderr = stderr;
            let err_thread =
                std::thread::spawn(move || read(stderr.as_mut().map(|p| p as &mut dyn Read)));
            let out = read(stdout.as_mut().map(|p| p as &mut dyn Read));
            let err = err_thread.join().unwrap_or_default();
            sender.send((out, err)).ok();
        });
        self.child = Some(child);
        self.output = Some(receiver);
        Ok(())
    }

    /// The id of the `codebase` process.
    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    /// Whether the `codebase` process still runs.
    pub fn running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    /// The processes of the pid files that are still running after a few seconds.
    pub fn remaining(&self) -> Vec<u32> {
        self.pid_files
            .iter()
            .filter_map(|file| fs::read_to_string(file).ok())
            .filter_map(|text| text.trim().parse().ok())
            .filter(|pid| !gone(*pid, Duration::from_secs(5)))
            .collect()
    }

    /// Waits up to `within` for the `codebase` process to exit, and returns its output. A
    /// process that does not exit is killed and is an error, as is an output that stays open
    /// (a process left behind holds it).
    pub fn finish(&mut self, within: Duration) -> Result<Output, Box<dyn Error>> {
        let mut child = self.child.take().ok_or("no codebase process")?;
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if start.elapsed() > within {
                child.kill().ok();
                child.wait().ok();
                return Err(format!("codebase did not exit within {within:?}").into());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let receiver = self.output.take().ok_or("no output")?;
        let (stdout, stderr) = receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "the output of codebase stays open: a process holds it")?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            child.kill().ok();
            child.wait().ok();
        }
        for file in &self.pid_files {
            if let Some(pid) = fs::read_to_string(file)
                .ok()
                .and_then(|text| text.trim().parse().ok())
            {
                kill(pid);
            }
        }
    }
}
