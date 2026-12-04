use std::collections::VecDeque;
use std::path::PathBuf;

const HEADER: &str = "# kalker-history-v1\n";
const MAX_BYTES: usize = 1024 * 1024;

pub(crate) struct History {
    pub(crate) capacity: usize,
    entries: VecDeque<(String, String)>,
    path: Option<PathBuf>,
}

impl History {
    pub(crate) fn open(capacity: usize, persist: bool) -> Self {
        let path = if persist && capacity > 0 {
            crate::distribution::history_dir().map(|path| path.join("history-results.tsv"))
        } else {
            None
        };
        let mut history = Self {
            capacity,
            entries: VecDeque::new(),
            path,
        };
        if let Some(source) = history
            .path
            .as_deref()
            .and_then(|path| crate::session::read_source(path).ok())
        {
            if let Some(source) = source.strip_prefix(HEADER) {
                for (line, preview) in source.lines().filter_map(|line| line.split_once('\t')) {
                    if let (Some(line), Some(preview)) = (unescape(line), unescape(preview)) {
                        history.push(line.trim(), &preview);
                    }
                }
            }
        }
        history
    }

    pub(crate) fn inputs(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(input, _)| input.as_str())
    }

    pub(crate) fn push(&mut self, input: &str, preview: &str) {
        if self.capacity == 0 || input.trim().is_empty() || input.len() > 4096 {
            return;
        }
        while self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries
            .push_back((input.into(), preview.chars().take(180).collect()));
    }

    pub(crate) fn recent(&self, count: usize) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .skip(self.entries.len().saturating_sub(count))
            .map(|(input, preview)| (input.as_str(), preview.as_str()))
    }

    pub(crate) fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let mut lines = Vec::new();
        let mut bytes = HEADER.len();
        for (input, preview) in self.entries.iter().rev() {
            let line = format!("{}\t{}\n", escape(input), escape(preview));
            if bytes + line.len() > MAX_BYTES {
                break;
            }
            bytes += line.len();
            lines.push(line);
        }
        let mut source = String::with_capacity(bytes);
        source.push_str(HEADER);
        for line in lines.into_iter().rev() {
            source.push_str(&line);
        }
        crate::session::atomic_write(path, source.as_bytes())
    }
}

fn escape(value: &str) -> String {
    let mut output = String::new();
    for c in value.chars() {
        match c {
            '\\' => output.push_str("\\\\"),
            '\t' => output.push_str("\\t"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            _ => output.push(c),
        }
    }
    output
}

fn unescape(value: &str) -> Option<String> {
    let mut output = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        output.push(if c == '\\' {
            match chars.next()? {
                '\\' => '\\',
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                _ => return None,
            }
        } else {
            c
        });
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_escaping_round_trips() {
        assert_eq!(
            unescape(&escape("строка\n\t\\\r")).as_deref(),
            Some("строка\n\t\\\r")
        );
        let mut history = History::open(2, false);
        for input in ["1", "2", "3"] {
            history.push(input, input);
        }
        assert_eq!(history.inputs().collect::<Vec<_>>(), ["2", "3"]);
        assert_eq!(history.recent(1).collect::<Vec<_>>(), [("3", "3")]);
    }
}
