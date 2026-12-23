use std::fmt::Write;

/// A script in a file, with inputs that the user can fill in before it runs (`MassEditTemplate.cs`).
///
/// The `##` lines at its start say what it is for. The `newvar name:value;` lines right after them are the inputs; the first
/// other line ends that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    /// With their `##`.
    pub preamble: Vec<String>,
    /// The names of the variables and their values.
    pub inputs: Vec<(String, String)>,
    /// The rest of the script.
    pub commands: String,
}

impl Template {
    /// `text` is that of the file.
    pub fn parse(name: impl Into<String>, text: &str) -> Self {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n").replace('\r', "\n");
        let mut lines = text.lines().peekable();
        let mut preamble = Vec::new();
        while let Some(line) = lines.next_if(|line| line.starts_with("##")) {
            preamble.push(line.to_owned());
        }
        let input = |line: &str| {
            let (name, value) = line.strip_prefix("newvar ")?.split_once(':')?;
            Some((name.to_owned(), value.strip_suffix(';').unwrap_or(value).to_owned()))
        };
        let mut inputs = Vec::new();
        while let Some(input) = lines.peek().and_then(|line| input(line)) {
            inputs.push(input);
            lines.next();
        }
        Self { name: name.into(), preamble, inputs, commands: lines.collect::<Vec<_>>().join("\n") }
    }

    /// The script with the inputs as they are now (`GenerateMassedit`). One with a preamble starts with nothing copied and no
    /// variables.
    pub fn script(&self) -> String {
        let mut script = self.preamble.join("\n");
        if !self.preamble.is_empty() {
            script.push_str("\nclear;\nclearvars;\n");
        }
        for (index, (name, value)) in self.inputs.iter().enumerate() {
            let line_break = if index > 0 { "\n" } else { "" };
            let _ = write!(script, "{line_break}newvar {name}:{value};");
        }
        script + "\n" + &self.commands
    }
}

#[cfg(test)]
mod tests {
    use super::Template;

    #[test]
    fn a_line_that_is_no_input_ends_the_header() {
        let template = Template::parse("a", "\u{feff}##b\r\nnewvar c:d:e;;\nnewvar f;\rnewvar g:h");
        assert_eq!(template.preamble, ["##b"]);
        assert_eq!(template.inputs, [("c".to_owned(), "d:e;".to_owned())]);
        assert_eq!(template.commands, "newvar f;\nnewvar g:h");
        assert_eq!(template.script(), "##b\nclear;\nclearvars;\nnewvar c:d:e;;\nnewvar f;\nnewvar g:h");
    }
}
