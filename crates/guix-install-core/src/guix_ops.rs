//! Drives the guix-heavy phases (`pull`, `system init`) through `libguix`,
//! folding its `ProgressEvent` stream into a [`libguix::progress::Summary`] and
//! reporting one unified `progress(status, pct)` update per batch — the same
//! monotonic milestone percentage (via [`ProgressModel`]) and status line the
//! CLI and GUI both render.
//!
//! Non-guix shell-outs stay in `exec.rs`; this is the only `libguix` entry
//! point. A current-thread tokio runtime is built per call and the async event
//! stream is run to completion via `block_on` — the phase fns are synchronous
//! and run on the install thread, so blocking here is correct.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::StreamExt;
use libguix::progress::{BuildStatus, Failure, Summary};
use libguix::{BuildOptions, Guix, InitOptions, Privilege, ProgressEvent, SystemPullOptions};
use tokio::signal::unix::{Signal, SignalKind, signal};

use crate::progress::{self, Phase, ProgressModel};
use crate::ui::UserInterface;

/// Builds a current-thread runtime. One per guix phase keeps the install thread
/// synchronous; the runtime is dropped when the phase returns.
fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("failed to build tokio runtime for guix op")
}

/// guix was stopped because the installer received this signal.
#[derive(Debug)]
struct Interrupted(i32);

impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "interrupted by signal {}", self.0)
    }
}

impl std::error::Error for Interrupted {}

/// Ignored signals stay ignored, as under `nohup` or in a background job.
fn is_ignored(kind: SignalKind) -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let mask = status.lines().find_map(|l| l.strip_prefix("SigIgn:"))?;
            u64::from_str_radix(mask.trim(), 16).ok()
        })
        .is_some_and(|mask| mask & (1 << (kind.as_raw_value() - 1)) != 0)
}

/// guix runs in its own session, so a Ctrl-C or a lost terminal only reaches the
/// installer.
fn listen(kind: SignalKind) -> Option<Signal> {
    if is_ignored(kind) {
        return None;
    }
    signal(kind).ok()
}

async fn received(listener: &mut Option<Signal>) {
    match listener {
        Some(s) => {
            s.recv().await;
        }
        None => std::future::pending().await,
    }
}

/// Exits like the signal's default action would, leaving mounts and resume state
/// as they are.
fn exit_if_interrupted(result: Result<()>) -> Result<()> {
    if let Err(e) = &result
        && let Some(Interrupted(signum)) = e.downcast_ref()
    {
        crate::installer_log::write_line("guix:", &e.to_string());
        std::process::exit(128 + signum);
    }
    result
}

/// Renders a `Failure` (or bare exit) into a one-line context string.
fn failure_message(summary: &Summary, op: &str) -> String {
    match &summary.failure {
        Some(Failure::Build { name, log_path }) => match log_path {
            Some(p) => format!("{op}: build failed: {name} (log: {p})"),
            None => format!("{op}: build failed: {name}"),
        },
        Some(Failure::Exit { code }) => format!("{op} exited with code {code}"),
        None => format!("{op} failed"),
    }
}

/// Runs `guix pull --channels=<channels>` as root, streaming progress.
///
/// `channels` is the generated `channels.scm`; `substitute_urls` are the
/// mode's authorized servers. Reports overall weighted progress for
/// [`Phase::Pull`].
pub fn run_pull(
    channels: &Path,
    substitute_urls: Vec<String>,
    ui: &dyn UserInterface,
    model: &ProgressModel,
) -> Result<()> {
    let rt = runtime()?;
    let result = rt.block_on(async move {
        let guix = Guix::discover()
            .await
            .context("could not locate the guix binary")?;

        let opts = SystemPullOptions {
            channels: Some(channels.to_path_buf()),
            build: BuildOptions {
                substitute_urls,
                ..Default::default()
            },
            privilege: Privilege::AlreadyRoot,
            ..Default::default()
        };

        let op = guix
            .pull()
            .as_root(opts)
            .map_err(|e| anyhow!("failed to start guix pull: {e}"))?;

        drive(op, Phase::Pull, "guix pull", ui, model).await
    });
    exit_if_interrupted(result)
}

/// Runs `guix system init <config> <target>` as root, streaming progress.
///
/// `substitute_urls` are the mode's authorized servers. Reports overall
/// weighted progress for [`Phase::Install`].
pub fn run_system_init(
    config_scm: &Path,
    target: &Path,
    substitute_urls: Vec<String>,
    ui: &dyn UserInterface,
    model: &ProgressModel,
) -> Result<()> {
    let rt = runtime()?;
    let result = rt.block_on(async move {
        let guix = Guix::discover()
            .await
            .context("could not locate the guix binary")?;

        let opts = InitOptions {
            build: BuildOptions {
                substitute_urls,
                fallback: true,
                ..Default::default()
            },
            privilege: Privilege::AlreadyRoot,
            ..Default::default()
        };

        let op = guix
            .system()
            .init(config_scm, target, opts)
            .map_err(|e| anyhow!("failed to start guix system init: {e}"))?;

        drive(op, Phase::Install, "guix system init", ui, model).await
    });
    exit_if_interrupted(result)
}

/// Emits one unified progress update: the monotonic milestone percentage and
/// the compact status line, rendered identically by the CLI and GUI.
fn emit_progress(model: &ProgressModel, phase: Phase, summary: &Summary, ui: &dyn UserInterface) {
    let overall = model.guix_update(phase, summary);
    let status = progress::summarize(summary);
    ui.progress(&status, Some(overall));
}

/// Consumes the op's event stream, folding batches into a `Summary` and
/// reporting progress. Bails with the captured failure on a non-zero exit, and
/// with [`Interrupted`] once guix is stopped after a signal.
async fn drive(
    mut op: libguix::Operation,
    phase: Phase,
    op_name: &str,
    ui: &dyn UserInterface,
    model: &ProgressModel,
) -> Result<()> {
    let mut summary = Summary::new();
    let mut exit_code: Option<i32> = None;
    // Ring buffer of the last complete guix lines, so a failure screen can show
    // the real error context (e.g. a git/SSL fetch failure) even when there's no
    // specific build log to fall back on.
    let mut recent: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    const RECENT_CAP: usize = 25;

    // Wake on guix output *or* a ~1s keep-alive tick. The tick keeps the bar
    // creeping and the elapsed clock ticking even while guix is silent (e.g. a
    // long channel git-fetch that emits nothing for minutes), so the display
    // never looks frozen.
    let mut keepalive = tokio::time::interval(std::time::Duration::from_secs(1));
    keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut sigint = listen(SignalKind::interrupt());
    let mut sighup = listen(SignalKind::hangup());

    loop {
        tokio::select! {
            signum = async {
                tokio::select! {
                    () = received(&mut sigint) => SignalKind::interrupt().as_raw_value(),
                    () = received(&mut sighup) => SignalKind::hangup().as_raw_value(),
                }
            } => {
                if let Some(cancel) = op.take_cancel() {
                    let _ = cancel.cancel().await;
                }
                return Err(Interrupted(signum).into());
            }
            maybe_batch = op.events_mut().next() => {
                let Some(batch) = maybe_batch else { break };
                for evt in &batch {
                    if let ProgressEvent::ExitSummary { code, .. } = evt {
                        exit_code = Some(*code);
                    }
                    // Surface guix's native output for context: redraw (`\r`)
                    // lines render in place, complete lines scroll. Only the
                    // complete lines go to the log file (redraws are transient).
                    let output = match evt {
                        ProgressEvent::Line { text, redraw, .. } => Some((text.clone(), *redraw)),
                        ProgressEvent::BuildStart { drv } => {
                            Some((format!("building {drv}..."), false))
                        }
                        _ => None,
                    };
                    if let Some((text, redraw)) = output {
                        let trimmed = text.trim_end_matches(['\r', '\n']);
                        if !trimmed.is_empty() {
                            ui.guix_output(trimmed, redraw);
                            if !redraw {
                                crate::installer_log::write_line("guix:", trimmed);
                                recent.push_back(trimmed.to_string());
                                if recent.len() > RECENT_CAP {
                                    recent.pop_front();
                                }
                            }
                        }
                    }
                    summary.ingest(evt);
                }
                emit_progress(model, phase, &summary, ui);
            }
            _ = keepalive.tick() => {
                emit_progress(model, phase, &summary, ui);
            }
        }
    }

    if exit_code == Some(0) {
        return Ok(());
    }

    let msg = failure_message(&summary, op_name);
    crate::installer_log::write_line("guix-fail:", &msg);
    if let Some(line) = &summary.last_status_line {
        crate::installer_log::write_line("guix-fail:", &format!("last: {line}"));
    }

    let failed: Vec<String> = summary
        .builds
        .values()
        .filter(|b| b.status == BuildStatus::Failed)
        .map(|b| b.drv.clone())
        .collect();

    let mut tail = String::new();
    for drv in &failed {
        if let Ok(out) = crate::exec::run_cmd(&["guix", "log", drv.as_str()])
            && !out.stdout.is_empty()
        {
            crate::installer_log::write_line("build-log:", &format!("{drv}\n{}", out.stdout));
            tail = out.stdout;
        }
    }

    // Build one detailed message shown identically to the user by both
    // frontends: the GUI renders it on the failure screen, the CLI prints it at
    // top level. It leads with the real error, then recent guix output for
    // context, then a specific build log if one failed, then the log path.
    let mut screen = msg.clone();
    if let Some(line) = &summary.last_status_line {
        screen.push_str(&format!("\n{line}"));
    }
    if !recent.is_empty() {
        screen.push_str("\n\n--- recent guix output ---\n");
        screen.push_str(&recent.iter().cloned().collect::<Vec<_>>().join("\n"));
    }
    if !tail.is_empty() {
        let lines: Vec<&str> = tail.lines().collect();
        let start = lines.len().saturating_sub(30);
        screen.push_str("\n\n--- build log (tail) ---\n");
        screen.push_str(&lines[start..].join("\n"));
    }
    screen.push_str(&format!(
        "\n\nFull log: {}",
        crate::installer_log::LIVE_LOG_PATH
    ));

    bail!("{}", screen)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;
    use std::sync::Mutex;

    use super::*;

    // A raised signal reaches every running `drive` in the process.
    static SERIAL: Mutex<()> = Mutex::new(());

    #[derive(Default)]
    struct Recorder {
        lines: RefCell<Vec<String>>,
        interrupt_on_output: bool,
    }

    impl UserInterface for Recorder {
        fn select(&mut self, _: &str, _: &[&str], _: usize) -> Result<usize> {
            unreachable!()
        }
        fn input(&mut self, _: &str, _: &str) -> Result<String> {
            unreachable!()
        }
        fn password(&mut self, _: &str) -> Result<zeroize::Zeroizing<String>> {
            unreachable!()
        }
        fn confirm(&mut self, _: &str, _: bool) -> Result<bool> {
            unreachable!()
        }
        fn info(&self, _: &str) {}
        fn warn(&self, _: &str) {}
        fn error(&self, _: &str) {}
        fn progress(&self, _: &str, _: Option<f32>) {}
        fn guix_output(&self, line: &str, _: bool) {
            self.lines.borrow_mut().push(line.to_owned());
            if self.interrupt_on_output {
                rustix::process::kill_process(
                    rustix::process::getpid(),
                    rustix::process::Signal::Int,
                )
                .expect("raise SIGINT");
            }
        }
    }

    fn drive_sh(script: &str, ui: &Recorder) -> Result<()> {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        runtime()?.block_on(async {
            let mut cmd = tokio::process::Command::new("sh");
            cmd.args(["-c", script]);
            let op = libguix::__test_support::operation_from_command(cmd)?;
            drive(op, Phase::Install, "guix", ui, &ProgressModel::new()).await
        })
    }

    #[test]
    fn started_builds_are_shown() {
        let ui = Recorder::default();
        drive_sh("echo 'building /gnu/store/abc-foo.drv...' >&2", &ui).expect("exit 0");
        assert_eq!(*ui.lines.borrow(), ["building /gnu/store/abc-foo.drv..."]);
    }

    #[test]
    fn interrupt_stops_guix() {
        if is_ignored(SignalKind::interrupt()) {
            return;
        }
        let ui = Recorder {
            interrupt_on_output: true,
            ..Recorder::default()
        };
        let err = drive_sh("echo $$; exec sleep 30", &ui).expect_err("interrupted");
        assert_eq!(err.to_string(), "interrupted by signal 2");
        let pid = &ui.lines.borrow()[0];
        assert!(!Path::new("/proc").join(pid).exists(), "guix still runs");
    }
}
