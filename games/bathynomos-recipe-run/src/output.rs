//! What the programs of a recipe say.

use std::io::{BufRead as _, BufReader, PipeReader, Read as _};

/// The bytes of a line that are read together.
const LINE_LIMIT: u64 = 400;

/// Reads `output` to its end, and calls `told` with each line that shows something.
pub fn each_line(output: PipeReader, mut told: impl FnMut(String)) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    while let Ok(1..) = output
        .by_ref()
        .take(LINE_LIMIT)
        .read_until(b'\n', &mut line)
    {
        let text = shown(&String::from_utf8_lossy(&line));
        line.clear();
        if !text.is_empty() {
            told(text);
        }
    }
}

/// What a terminal would leave of a line.
fn shown(line: &str) -> String {
    let line = line.trim_end();
    let last = line.rsplit('\r').next().unwrap_or(line);
    last.chars().filter(|c| !c.is_control()).collect()
}
