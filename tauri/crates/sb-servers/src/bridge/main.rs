//! `Smithbox.Mcp`: for clients that start a command instead of opening an address. It passes messages between its standard
//! input and output and the MCP server of the running Smithbox (`src/Smithbox.Mcp/Program.cs`). It only looks at what it
//! needs to send a message, so every tool that Smithbox has works through it.
//!
//! `Smithbox.Mcp [--port 22730] [--url http://127.0.0.1:22730/mcp]`

mod endpoint;
mod events;
mod remote;

use std::io::Write;
use std::process::ExitCode;
use std::rc::Rc;

use endpoint::Endpoint;
use hyper::StatusCode;
use remote::{Message, Remote};
use serde_json::{json, Value};
use tokio::io::{stdin, stdout, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::{JoinSet, LocalSet};

fn main() -> ExitCode {
    let arguments: Vec<_> =
        std::env::args_os().skip(1).map(|argument| argument.to_string_lossy().into_owned()).collect();
    let endpoint = match Endpoint::parse(&arguments) {
        Ok(endpoint) => endpoint,
        Err(message) => {
            say(&format!("{message}\nUsage: Smithbox.Mcp [--port <port>] [--url <http://127.0.0.1:port/mcp>]"));
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            say(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    let code = LocalSet::new().block_on(&runtime, run(endpoint));
    // The thread that reads the input may wait for a line that never comes
    runtime.shutdown_background();
    code
}

/// For whoever reads the client's log. There may be nobody.
fn say(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// Ends when the client closes the input, or a message can't reach Smithbox. The client can start this program again then.
async fn run(endpoint: Endpoint) -> ExitCode {
    let (output, lines) = mpsc::unbounded_channel();
    let remote = Rc::new(Remote::new(endpoint));
    let mut writing = tokio::task::spawn_local(write_lines(lines));
    let code = tokio::select! {
        code = forward(remote.clone(), &output) => {
            let _ = output.send(None);
            let _ = writing.await;
            code
        }
        // The client is gone
        _ = &mut writing => ExitCode::SUCCESS,
    };
    remote.close().await;
    code
}

/// What goes to the client. `None` is the end.
type Output = UnboundedSender<Option<String>>;

async fn write_lines(mut lines: UnboundedReceiver<Option<String>>) {
    let mut output = stdout();
    while let Some(Some(line)) = lines.recv().await {
        if output.write_all(format!("{line}\n").as_bytes()).await.is_err() || output.flush().await.is_err() {
            break;
        }
    }
}

async fn forward(remote: Rc<Remote>, output: &Output) -> ExitCode {
    let mut input = BufReader::new(stdin());
    let (ended, mut end) = mpsc::unbounded_channel();
    // Each request waits for its answer on its own, so that a client can cancel one, or ask something else meanwhile. Only
    // what works with the project goes one after the other: an undo that overtakes an edit would undo another
    let mut requests = JoinSet::new();
    let (calls, waiting) = mpsc::unbounded_channel();
    requests.spawn_local(send_calls(remote.clone(), waiting, output.clone(), ended.clone()));
    let mut line = Vec::new();
    let end = loop {
        tokio::select! {
            read = input.read_until(b'\n', &mut line) => match read {
                Ok(0) if line.is_empty() => break None,
                Err(_) => break None,
                Ok(_) => {
                    let message = Message::parse(&line);
                    if message.is_none() && !line.trim_ascii().is_empty() {
                        say(&format!("This isn't a message: {}", String::from_utf8_lossy(&line).trim_end()));
                    }
                    line.clear();
                    let Some(message) = message else { continue };
                    // The rest means something only in its order, and nothing works before `initialize`
                    let in_order = message.id.is_none() || message.is_initialize;
                    if message.is_call {
                        let _ = calls.send(message);
                        continue;
                    }
                    let sent = send(remote.clone(), message, output.clone(), ended.clone());
                    if in_order {
                        sent.await;
                    } else {
                        requests.spawn_local(sent);
                    }
                }
            },
            Some(end) = end.recv() => break Some(end),
            Some(_) = requests.join_next() => {}
        }
    };
    drop(calls);
    match end {
        // The answers that are still to come. A client that only wrote its requests to a pipe reads them
        None => {
            while requests.join_next().await.is_some() {}
            ExitCode::SUCCESS
        }
        Some(text) => {
            // The others fail like it, and each answers
            let rest = async { while requests.join_next().await.is_some() {} };
            let _ = tokio::time::timeout(std::time::Duration::from_secs(1), rest).await;
            say(&text);
            ExitCode::FAILURE
        }
    }
}

async fn send_calls(
    remote: Rc<Remote>,
    mut waiting: UnboundedReceiver<Message>,
    output: Output,
    ended: UnboundedSender<String>,
) {
    while let Some(message) = waiting.recv().await {
        // Meanwhile the client may not want it any more
        if !remote.is_cancelled(&message) {
            send(remote.clone(), message, output.clone(), ended.clone()).await;
        }
    }
}

/// Sends one message and passes on what comes back.
async fn send(remote: Rc<Remote>, message: Message, output: Output, ended: UnboundedSender<String>) {
    let answer = match remote.send(&message).await {
        Ok(answer) if !answer.status.is_success() => {
            let is_over = remote.has_session() && answer.status == StatusCode::NOT_FOUND;
            let error = error_of(answer).await;
            if is_over {
                // Smithbox was closed meanwhile. The client can start this program again, for a new session
                let _ = ended.send(format!("Smithbox has ended this session ({})", error["message"]));
            }
            if let Some(id) = &message.id {
                reply(&output, id, error);
            }
            return;
        }
        Ok(answer) => pass_on(&remote, &message, answer, &output).await,
        Err(reason) => Err(reason),
    };
    let Err(reason) = answer else { return };
    let text = format!(
        "Could not reach Smithbox at {} ({reason}). Start Smithbox, open a project, and turn on Settings > System > MCP \
        Server > Enable MCP Server (the port must match).",
        remote.endpoint.url
    );
    if let Some(id) = &message.id {
        reply(&output, id, json!({ "code": -32603, "message": text }));
    }
    let _ = ended.send(text);
}

fn reply(output: &Output, id: &Value, error: Value) {
    // Fails when the client is gone
    let _ = output.send(Some(json!({ "jsonrpc": "2.0", "id": id, "error": error }).to_string()));
}

/// Fails with the reason when a request stays without its answer.
async fn pass_on(
    remote: &Rc<Remote>,
    message: &Message,
    mut answer: remote::Answer,
    output: &Output,
) -> Result<(), String> {
    let mut is_answered = message.id.is_none();
    while let Some(data) = answer.next().await {
        if !is_answered {
            let data: Value = serde_json::from_slice(&data).unwrap_or_default();
            is_answered = data.get("method").is_none() && data.get("id") == message.id.as_ref();
            if is_answered && message.is_initialize && data.get("result").is_some() {
                // Before the client knows of it, because it goes on at once
                remote.begin_session(&answer, data["result"]["protocolVersion"].as_str());
                tokio::task::spawn_local(listen(remote.clone(), output.clone()));
            }
        }
        let _ = output.send(Some(line_of(&data)));
    }
    // Then none comes
    let is_over = is_answered || remote.is_cancelled(message);
    is_over.then_some(()).ok_or_else(|| "it closed the connection before the answer".to_owned())
}

/// Passes on what Smithbox says by itself, until it closes the session. The next message of the client shows that then.
async fn listen(remote: Rc<Remote>, output: Output) {
    // Again, because a connection can also break by itself
    while let Some(mut answer) = remote.listen().await.ok().filter(|answer| answer.status.is_success()) {
        while let Some(data) = answer.next().await {
            let _ = output.send(Some(line_of(&data)));
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}

/// Between the values of JSON, the end of a line is only a space.
fn line_of(data: &[u8]) -> String {
    String::from_utf8_lossy(data).trim().replace(['\r', '\n'], " ")
}

/// The error object that Smithbox sent, or else what the status means.
async fn error_of(mut answer: remote::Answer) -> Value {
    let status = answer.status;
    while let Some(data) = answer.next().await {
        let message = serde_json::from_slice::<Value>(&data).unwrap_or_default();
        if message["error"]["message"].is_string() {
            return message["error"].clone();
        }
    }
    let name = status.canonical_reason().unwrap_or_default();
    let message = format!("Response status code does not indicate success: {} ({name}).", status.as_u16());
    json!({ "code": -32603, "message": message })
}
