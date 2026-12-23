undef $/;
sub edit { my ($f, $s) = @_; open F, $f; my $t = <F>; close F; $_ = $t; $s->(); open F, ">$f"; print F $_; close F; }
edit("chars.rs", sub {
  s{//! \.NET's view.*?ScriptLuaLang\)\.\n}{//! .NET's view of characters: what `char.IsLetter` and its like say, and upper case. Code that looks at the names in a script
//! must use these. Rust's own answers differ for some characters and follow newer versions of Unicode with every release,
//! while what is a name, a space or a digit in a script must stay as it is in the C#. The tables come from .NET itself
//! (tauri/parity-app, ScriptLuaLang).
}s or die;
});
edit("source.rs", sub {
  s{(use|/// How many UTF-16)}{use super::lexer::LuaToken;\n\n$1} or die;
  s{(    /// Where a UTF-16 unit is)}{    /// A token's text
    pub fn text(&self, token: &LuaToken) -> &str {
        self.slice(token.start, token.length)
    }

$1} or die;
});
edit("parser.rs", sub {
  s{    /// A token's text\n    pub fn text\(&self, token: &LuaToken\) -> &str \{\n        self.source.slice\(token.start, token.length\)\n    \}\n}{    /// A token's text
    pub fn text(&self, token: &LuaToken) -> &str {
        self.source.text(token)
    }

    /// The line a node starts on
    pub fn line_of(&self, node: &impl LuaNode) -> usize {
        self.tokens.get(node.first()).map_or(0, |token| token.line)
    }
} or die;
  s{    fn text\(&self, token: &LuaToken\) -> &'a str \{\n        self.source.slice\(token.start, token.length\)}{    fn text(&self, token: &LuaToken) -> &'a str {\n        self.source.text(token)} or die;
  s{needs less than 3 KB for one level in a debug build, and less than 1 KB in a release build}{needs up to 4 KB for one level in a debug build, and less than 1 KB in a release build} or die;
});
edit("references.rs", sub { s{let line = parse.tokens.get\(tree\[call\].first\).map_or\(0, \|token\| token.line\);}{let line = parse.line_of(&tree[call]);} or die; });
