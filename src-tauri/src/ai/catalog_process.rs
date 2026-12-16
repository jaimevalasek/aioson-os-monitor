//! A short-lived control session. No prompt, conversation or tool requests.
use super::catalog::{CatalogError, Model, discover};
use super::provider::{CODEX_DISABLED_FEATURES, resolve_executable, scratch_dir};
use crate::settings::AiProvider;
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

fn configure(command: &mut Command, provider: AiProvider) {
    match provider {
        AiProvider::Claude => {
            command.args([
                "-p",
                "--verbose",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--no-session-persistence",
                "--tools",
                "",
                "--strict-mcp-config",
                "--safe-mode",
                "--settings",
                r#"{"disableAllHooks":true}"#,
                "--disable-slash-commands",
            ]);
        }
        AiProvider::Codex => {
            command.args(["app-server", "--listen", "stdio://"]);
            for feature in CODEX_DISABLED_FEATURES {
                command.args(["--disable", feature]);
            }
        }
        AiProvider::None => unreachable!(),
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
}

fn classify(error: &Value) -> CatalogError {
    let message = error.to_string().to_ascii_lowercase();
    if [
        "unauthorized",
        "authentication",
        "not logged in",
        "login required",
        "sign in",
        "not authenticated",
        "invalid api key",
        "forbidden",
        "401",
        "403",
        "access denied",
    ]
    .iter()
    .any(|pattern| message.contains(pattern))
    {
        CatalogError::Access
    } else {
        CatalogError::Failed
    }
}

fn receive(reader: &mut impl BufRead, request: &Value) -> Result<Value, CatalogError> {
    loop {
        let mut line = String::new();
        if reader
            .read_line(&mut line)
            .map_err(|_| CatalogError::Failed)?
            == 0
            || !line.ends_with('\n')
        {
            return Err(CatalogError::Failed);
        }
        let mut row: Value = serde_json::from_str(&line).map_err(|_| CatalogError::Failed)?;
        if request["type"] == "control_request" {
            let Some(reply) = row.get_mut("response") else {
                continue;
            };
            if reply["request_id"] != request["request_id"] {
                continue;
            }
            if reply["subtype"] != "success" {
                return Err(classify(reply));
            }
            return reply
                .get_mut("response")
                .map(Value::take)
                .ok_or(CatalogError::Failed);
        }
        if row["id"] == request["id"] {
            if let Some(error) = row.get("error") {
                return Err(classify(error));
            }
            return row
                .get_mut("result")
                .map(Value::take)
                .ok_or(CatalogError::Failed);
        }
    }
}

fn dialogue(
    provider: AiProvider,
    mut input: ChildStdin,
    output: ChildStdout,
) -> Result<Vec<Model>, CatalogError> {
    let mut reader = BufReader::new(output.take(MAX_BYTES));
    discover(provider, |request| {
        writeln!(input, "{request}").map_err(|_| CatalogError::Failed)?;
        if request["method"] == "initialized" {
            return Ok(Value::Null);
        }
        receive(&mut reader, &request)
    })
}

fn wait_for_reply(
    rx: mpsc::Receiver<Result<Vec<Model>, CatalogError>>,
    cancelled: &AtomicBool,
    deadline: Instant,
) -> Result<Vec<Model>, CatalogError> {
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(CatalogError::Cancelled);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(CatalogError::Timeout);
        }
        match rx.recv_timeout(remaining.min(Duration::from_millis(50))) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Err(CatalogError::Failed),
            Err(RecvTimeoutError::Timeout) => continue,
        }
    }
}

fn run(
    mut command: Command,
    provider: AiProvider,
    cancelled: &AtomicBool,
) -> Result<Vec<Model>, CatalogError> {
    let deadline = Instant::now() + TIMEOUT;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => CatalogError::NotInstalled,
            std::io::ErrorKind::PermissionDenied => CatalogError::Access,
            _ => CatalogError::Failed,
        })?;
    let (tx, rx) = mpsc::channel();
    let pipes = child.stdin.take().zip(child.stdout.take());
    let worker = std::thread::Builder::new()
        .name("ai-catalog".into())
        .spawn(move || {
            if let Some((input, output)) = pipes {
                let _ = tx.send(dialogue(provider, input, output));
            }
        });
    let result = wait_for_reply(rx, cancelled, deadline);
    // Close even if the CLI ignores EOF, is blocked writing, or never answers.
    let _ = child.kill();
    let _ = child.wait();
    if let Ok(worker) = worker
        && worker.is_finished()
    {
        let _ = worker.join();
    }
    result
}

pub(super) fn fetch(
    provider: AiProvider,
    cancelled: &AtomicBool,
) -> Result<Vec<Model>, CatalogError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(CatalogError::Cancelled);
    }
    let program = resolve_executable(provider).ok_or(CatalogError::NotInstalled)?;
    let scratch = scratch_dir(&std::env::temp_dir());
    fs::create_dir(&scratch).map_err(|_| CatalogError::Failed)?;
    let mut command = Command::new(program);
    command.current_dir(&scratch);
    configure(&mut command, provider);
    let result = run(command, provider, cancelled);
    let _ = fs::remove_dir_all(&scratch);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test] // AC-MS-01 AC-MS-03
    fn timeout_and_cancellation_bound_the_whole_dialogue() {
        let (_tx, rx) = mpsc::channel();
        assert_eq!(
            wait_for_reply(rx, &AtomicBool::new(false), Instant::now()).unwrap_err(),
            CatalogError::Timeout
        );
        let (_tx, rx) = mpsc::channel();
        assert_eq!(
            wait_for_reply(rx, &AtomicBool::new(true), Instant::now() + TIMEOUT).unwrap_err(),
            CatalogError::Cancelled
        );
    }

    #[test] // AC-MS-01 AC-MS-03
    fn only_the_correlated_reply_is_used_and_raw_errors_never_leave_the_process_boundary() {
        let mut input = &b"{\"method\":\"notice\"}\n{\"id\":7,\"result\":{}}\n{\"id\":8,\"error\":{\"message\":\"401 private-data\"}}\n"[..];
        let error = receive(&mut input, &json!({"id":8})).unwrap_err();
        assert_eq!(serde_json::to_string(&error).unwrap(), "\"access\"");
        assert_eq!(
            receive(&mut &b"{\"id\":9"[..], &json!({"id":9})).unwrap_err(),
            CatalogError::Failed
        );
    }
}
