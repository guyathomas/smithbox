//! `get_recent_logs` (`McpLog.cs`, `McpLogTools.cs`), from the log that the program's log window shows.

use sb_contract::event::LogLevel;
use sb_core::app_host::log;
use serde_json::{json, Value};

use super::super::tool::{Kind, Tool, ToolCall, ToolError, ToolResult};

/// What the tool's description promises. The program keeps more.
const KEPT: usize = 500;

const LONGEST_DETAILS: usize = 1000;

pub(super) fn tool() -> Tool {
    Tool::reads(
        "get_recent_logs",
        "Read Smithbox's log",
        "Recent messages from Smithbox's log (newest last): what it told the user, such as warnings from an edit, a load \
        or a save. The last 500 messages are kept. Pass the returned 'next' as 'since' to get only newer messages.",
    )
    .option(
        "minLevel",
        Kind::Text,
        "information",
        "Lowest level to include: debug, information (default), warning or error.",
    )
    .option(
        "since",
        Kind::Long,
        0,
        "Only messages after this sequence number (the 'next' of an earlier call). 0 for all.",
    )
    .option(
        "category",
        Kind::Text,
        Value::Null,
        "Only messages whose category (the part of Smithbox that logged it, e.g. MapEditorScreen) contains this text.",
    )
    .option(
        "limit",
        Kind::Integer,
        50,
        "Most messages to return (the newest ones), 1–200. Default 50.",
    )
    .runs(recent)
}

fn parse_level(text: &str) -> ToolResult<LogLevel> {
    match text.trim().to_lowercase().as_str() {
        "" | "info" | "information" => Ok(LogLevel::Information),
        "trace" | "debug" => Ok(LogLevel::Debug),
        "warn" | "warning" => Ok(LogLevel::Warning),
        "error" | "critical" => Ok(LogLevel::Error),
        _ => Err(ToolError::new(format!("Unknown level '{text}'. Use debug, information, warning or error."))),
    }
}

fn recent(call: &ToolCall) -> ToolResult<Value> {
    let least = parse_level(call.text("minLevel"))?;
    let since = call.long("since");
    let category = call.given("category").filter(|text| !text.trim().is_empty()).map(str::to_lowercase);
    let limit = call.limit("limit", 200);

    let lines = log::lines(0);
    let next = lines.last().map_or(0, |line| line.number);
    let kept = lines.iter().rev().take(KEPT).filter(|line| {
        line.level >= least
            && i64::from(line.number) > since
            && category.as_ref().is_none_or(|category| line.source.to_lowercase().contains(category))
    });
    let mut shown: Vec<_> = kept.take(limit).collect();
    shown.reverse();
    let messages = shown.into_iter().map(|line| {
        json!({
            "seq": line.number,
            "time": line.time,
            "level": match line.level {
                LogLevel::Debug => "debug",
                LogLevel::Information => "information",
                LogLevel::Warning => "warning",
                LogLevel::Error => "error",
            },
            "category": line.source,
            "message": line.text,
            // Can be a whole backtrace
            "exception": line.details.as_ref().map(|details| details.chars().take(LONGEST_DETAILS).collect::<String>())
        })
    });
    Ok(json!({ "next": next, "messages": messages.collect::<Vec<_>>() }))
}
