//! Reads `Report.wer`, which Windows writes when a program crashes or hangs and nothing in it, such
//! as a crash logger, was faster.
#[cfg(test)]
mod tests;

use crate::text::{decode, hex, plain, some};
use serde::Serialize;

/// Windows writes few of them, up to `Sig[9]`.
const MOST_FIELDS: usize = 32;
/// Milliseconds from 1601, where Windows starts to count, to 1970.
const TO_1970: i64 = 11_644_473_600_000;

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// `APPCRASH` or `BEX64` for a crash, `AppHangB1` for a hang.
    pub event: Option<String>,
    /// The name of the program that crashed.
    pub program: Option<String>,
    pub module: Option<String>,
    /// Such as 0xC0000005. The exit code of the program is the same.
    pub code: Option<u32>,
    /// The place in the module.
    pub offset: Option<u32>,
    /// Milliseconds since 1970, UTC.
    pub time: Option<i64>,
}

/// Reads a report. None if it is not one.
pub fn read(bytes: &[u8]) -> Option<Report> {
    let mut report = Report::default();
    let mut fields: Vec<[String; 2]> = Vec::new();
    for line in plain(bytes).split(|byte| *byte == b'\n') {
        let line = decode(line);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if let Some((at, part)) = key
            .strip_prefix("Sig[")
            .and_then(|key| key.split_once("]."))
        {
            let Some(at) = at.parse().ok().filter(|at| *at < MOST_FIELDS) else {
                continue;
            };
            if fields.len() <= at {
                fields.resize_with(at + 1, Default::default);
            }
            fields[at][usize::from(part == "Value")] = some(value).unwrap_or_default();
        } else if key == "EventType" {
            report.event = some(value);
        } else if key == "EventTime" {
            let time = value.trim().parse::<i64>().ok();
            report.time = time.map(|time| time / 10_000 - TO_1970);
        }
    }
    let crash = matches!(report.event.as_deref(), Some("APPCRASH"));
    let blocked = report
        .event
        .as_deref()
        .is_some_and(|event| event.starts_with("BEX"));
    // The names are in the language of Windows. The places depend on the kind of the report.
    let field = |name: &str, at: Option<usize>| {
        let named = fields.iter().find(|field| field[0] == name);
        let value = &named.or_else(|| fields.get(at?))?[1];
        Some(value.clone()).filter(|value| !value.is_empty())
    };
    report.program = field("Application Name", Some(0));
    report.module = field("Fault Module Name", (crash || blocked).then_some(3));
    let place = |crashed: usize, stopped: usize| match (crash, blocked) {
        (true, _) => Some(crashed),
        (_, true) => Some(stopped),
        _ => None,
    };
    report.code = field("Exception Code", place(6, 7))
        .as_deref()
        .and_then(hex);
    // It has 16 digits, but no module is that big.
    let offset = field("Exception Offset", place(7, 6));
    let offset = offset.and_then(|offset| u64::from_str_radix(&offset, 16).ok());
    report.offset = offset.and_then(|offset| offset.try_into().ok());
    report.event.is_some().then_some(report)
}
