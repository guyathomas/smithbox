using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using System.Buffers.Binary;
using System.Globalization;
using System.Reflection;
using System.Text.RegularExpressions;

namespace Smithbox.Parity.MsbTables;

/// <summary>Which name an index in the file stands for.</summary>
public sealed record Reference(string Member, string List, bool SubType, bool NoReferrer);

/// <summary>Turns the C# that reads or writes a type into steps.</summary>
public sealed class Layout(Source source, Type game, Report report)
{
    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

    private static readonly Dictionary<string, (string Rust, int Size)> Scalars = new()
    {
        ["SByte"] = ("i8", 1), ["Byte"] = ("u8", 1), ["Int16"] = ("i16", 2), ["UInt16"] = ("u16", 2), ["Int32"] = ("i32", 4),
        ["UInt32"] = ("u32", 4), ["Int64"] = ("i64", 8), ["UInt64"] = ("u64", 8), ["Single"] = ("f32", 4), ["Double"] = ("f64", 8),
        ["Boolean"] = ("bool", 1),
    };

    /// <summary>Array lengths, which only the reader knows.</summary>
    public Dictionary<MemberInfo, int> Lengths { get; } = [];

    /// <summary>Offsets the writer asks for again, which so are fields.</summary>
    public HashSet<MemberInfo> Kept { get; } = [];

    /// <summary>Lists and arrays of any length.</summary>
    public HashSet<MemberInfo> Lists { get; } = [];

    private HashSet<string> OwnIds { get; } = [];

    /// <summary>Members the reader sets, to find the properties that never reach the file.</summary>
    public HashSet<MemberInfo> Used { get; } = [];

    // ---- Members ----

    public static MemberInfo Member(Type type, string name)
    {
        for (; type != null && type != typeof(object); type = type.BaseType)
        {
            if (type.GetProperty(name, All) is { } property)
                return property;
            if (type.GetField(name, All) is { } field)
                return field;
        }
        return null;
    }

    public static Type TypeOf(MemberInfo member) => member is PropertyInfo p ? p.PropertyType : ((FieldInfo)member).FieldType;

    private static string RustScalar(Type type) => type != null && Scalars.TryGetValue(type.Name, out var s) ? s.Rust : null;

    // ---- References ----

    private readonly Dictionary<Type, Dictionary<string, Reference>> _references = [];

    /// <summary>The index members of a type, from GetNames.</summary>
    public Dictionary<string, Reference> References(Type type)
    {
        if (type == null || type == typeof(object))
            return [];
        if (_references.TryGetValue(type, out var found))
            return found;
        var result = new Dictionary<string, Reference>(References(type.BaseType));
        _references[type] = result;
        if (source.Method(type, "GetNames") is { } method)
            foreach (var statement in Source.Statements(method).SelectMany(Flatten))
                AddReference(type, statement, result);

        // The other way round must agree
        if (source.Method(type, "GetIndices") is { } back)
            foreach (var statement in Source.Statements(back).SelectMany(Flatten))
                CheckIndex(type, statement, result);
        return result;
    }

    private static IEnumerable<StatementSyntax> Flatten(StatementSyntax statement) => statement switch
    {
        BlockSyntax block => block.Statements.SelectMany(Flatten),
        ForStatementSyntax loop => Flatten(loop.Statement),
        ForEachStatementSyntax loop => Flatten(loop.Statement),
        _ => [statement],
    };

    private void AddReference(Type type, StatementSyntax statement, Dictionary<string, Reference> result)
    {
        var text = Clean(statement);
        // Loops fill an array made just before; nested objects have their own GetNames
        if (Regex.IsMatch(text, @"^\w+ = new string\[|^base\.GetNames\(|^\w+\.GetNames\(|is MSB\.Shape\.Composite"))
            return;
        var match = Regex.Match(text, @"^(?<name>\w+)(\[\w+\])? = (MSB\.)?FindNames?(?<sub>InSubType)?\((?<list>[\w.]+(\.FindAll\(e => .*?\)\))?), (typeof\((?<of>[\w.]+)\), )?(?<index>\w+)(\[\w+\])?\);$");
        if (match.Success && List(match.Groups["list"].Value, match.Groups["of"].Value) is { } list)
            result[match.Groups["index"].Value] = new(match.Groups["name"].Value, list, match.Groups["sub"].Success, false);
        else
            report.Add(type, $"GetNames has a statement that needs a hook: {text}");
    }

    private void CheckIndex(Type type, StatementSyntax statement, Dictionary<string, Reference> result)
    {
        var text = Clean(statement);
        if (Regex.IsMatch(text, @"^\w+ = new \w+\[|BoneNames\.(Any|ContainsKey|Add)\(|^lookups\.BoneNames\[|^base\.GetIndices\(|^\w+\.GetIndices\(|is MSB\.Shape\.Composite"))
            return;
        var match = Regex.Match(text, @"^(?<index>\w+)(\[\w+\])? = (\(\w+\))?(MSB\.)?Find(Index|Indices|ShortIndices)(?<sub>OfSubType)?\((?<this>(this|entry), )?(?<list>[\w.]+(\.FindAll\(e => .*?\)\))?), (typeof\((?<of>[\w.]+)\), )?(?<name>\w+)(\[\w+\])?\);$");
        if (!match.Success)
        {
            report.Add(type, $"GetIndices has a statement that needs a hook: {text}");
            return;
        }
        var list = List(match.Groups["list"].Value, match.Groups["of"].Value);
        var index = match.Groups["index"].Value;
        var name = match.Groups["name"].Value;
        if (!result.TryGetValue(index, out var reference))
            report.Add(type, $"GetIndices sets {index} from {name}, but GetNames doesn't read it");
        else if (reference.Member != name || reference.List != list || reference.SubType != match.Groups["sub"].Success)
            report.Add(type, $"GetNames and GetIndices differ for {index}: {reference.Member} in {reference.List}, {name} in {list}");
        else if (!match.Groups["this"].Success)
        {
            report.Add(type, $"{name} is looked up without its owner: exact names only, and another message when it is missing");
            result[index] = reference with { NoReferrer = true };
        }
    }

    /// <summary><c>entries.Parts</c> is Parts, <c>msb.Events.PatrolInfo</c> the kind of that list: Events.PatrolInfo.</summary>
    private string List(string text, string of)
    {
        if (Regex.Match(text, @"^entries\.(\w+)\.FindAll\(e => e\.GetType\(\) == typeof\(([\w.]+)\)\)$") is { Success: true } all)
            return $"{all.Groups[1].Value}.{all.Groups[2].Value.Split('.')[^1]}";
        var parts = text.Split('.');
        if (parts[0] == "entries" && parts.Length == 2)
            return of == "" ? parts[1] : $"{parts[1]}.{of.Split('.')[^1]}";
        if (parts[0] == "msb" && parts.Length == 3)
        {
            var kind = game.GetProperty(parts[1])?.PropertyType.GetProperty(parts[2])?.PropertyType.GetGenericArguments()[0].Name;
            return kind == null ? null : $"{parts[1]}.{kind}";
        }
        if (parts[0] == "lookups" && parts.Length == 2)
            return parts[1] == "Collisions" ? "Parts.Collision" : parts[1];
        return parts.Length == 1 && char.IsLower(text[0]) ? char.ToUpperInvariant(text[0]) + text[1..] : null;
    }

    // ---- Statements ----

    private static string Clean(CSharpSyntaxNode node) => Regex.Replace(node.WithoutTrivia().ToString(), @"\s+", " ");

    /// <summary>What a value in the C# is.</summary>
    private sealed record Value
    {
        public MemberInfo Member;
        public string Item;
        public string Cast;
        public string Local;
        public string Constant;
        public bool Kind, Id;
        /// <summary><c>X ? 1 : 0</c></summary>
        public bool Flag;
    }

    private Value Parse(Type type, ExpressionSyntax e)
    {
        switch (e)
        {
            case ParenthesizedExpressionSyntax p:
                return Parse(type, p.Expression);
            case CastExpressionSyntax cast:
                var inner = Parse(type, cast.Expression);
                return inner == null ? null : inner with { Cast = inner.Cast ?? cast.Type.ToString() };
            case LiteralExpressionSyntax literal when literal.Token.Value is IConvertible number and not (string or bool):
                return new() { Constant = number.ToString(CultureInfo.InvariantCulture) };
            case LiteralExpressionSyntax literal when literal.Token.Value is bool b:
                return new() { Constant = b ? "1" : "0" };
            case PrefixUnaryExpressionSyntax { RawKind: (int)SyntaxKind.UnaryMinusExpression } minus:
                return Parse(type, minus.Operand) is { Constant: { } c } ? new() { Constant = c.StartsWith('-') ? c[1..] : "-" + c } : null;
            case ConditionalExpressionSyntax { Condition: { } condition } conditional
                when Clean(conditional.WhenTrue) == "1" && Clean(conditional.WhenFalse) == "0":
                return Parse(type, condition) is { Member: not null } flag ? flag with { Flag = true } : null;
            case ElementAccessExpressionSyntax access when access.ArgumentList.Arguments.Count == 1:
                return Parse(type, access.Expression) is { Member: not null } array
                    ? array with { Item = Clean(access.ArgumentList.Arguments[0]) } : null;
            case MemberAccessExpressionSyntax { Expression: ThisExpressionSyntax } own:
                return Parse(type, own.Name);
            case MemberAccessExpressionSyntax when Clean(e) == "Shape.Type":
                return new() { Local = "shapeType" };
            case IdentifierNameSyntax name:
                var text = name.Identifier.Text;
                if (text == "id")
                    return new() { Id = true };
                if (text == "Type" && type.IsNested && type.GetProperty("Type", BindingFlags.Instance | BindingFlags.NonPublic) != null)
                    return new() { Kind = true };
                return Member(type, text) is { } member ? new() { Member = member } : new() { Local = text };
            default:
                return null;
        }
    }

    /// <summary>The steps of the method that reads or writes a type.</summary>
    public List<Op> Body(Type type, BaseMethodDeclarationSyntax method, bool write) => Block(type, Source.Statements(method), write);

    private List<Op> Block(Type type, IReadOnlyList<StatementSyntax> statements, bool write)
    {
        var result = new List<Op>();
        // The steps after a jump go into its block
        var current = result;
        for (var i = 0; i < statements.Count; i++)
        {
            var statement = statements[i];
            if (statement is ThrowStatementSyntax or EmptyStatementSyntax)
                continue;
            var text = Clean(statement);
            if (Regex.IsMatch(text, @"^(long|var|int) \w+ = \(?(int\))?b[rw]\.Position;$"))
                continue;

            if (write && Regex.IsMatch(text, @"^int \w+Pad = bw\.VarintLong \? \w+ : \w+;$"))
            {
                report.Add(type, $"a hook needs this: {text}");
                continue;
            }

            if (statement is IfStatementSyntax check && text.StartsWith("if (!BinaryReaderEx.IgnoreAsserts)"))
            {
                Checks(result, check.Statement);
                continue;
            }
            // X = br.GetUTF16(start + xOffset)
            if (!write && Regex.Match(text, @"^(\w+) = br\.Get(UTF16|ShiftJIS|ASCII)\(\w+ \+ (\w+)\);$") is { Success: true } aside
                && Member(type, aside.Groups[1].Value) is { } textMember)
            {
                Used.Add(textMember);
                var name = aside.Groups[3].Value;
                // Right after a jump to the same place
                if (result.LastOrDefault() is { Body.Count: 0 } same && same.Is("at") && same.Label == name)
                {
                    same.Body.Add(Text(textMember, aside.Groups[2].Value, text));
                    current = result;
                    continue;
                }
                result.Add(new Op { Text = $"at({name})", Key = "at", Label = name, Body = [Text(textMember, aside.Groups[2].Value, text)], Source = text });
                continue;
            }
            if (Jump(statement, write) is { } label)
            {
                var at = new Op { Text = $"at({label})", Key = "at", Label = label, Body = [], Source = text };
                result.Add(at);
                current = at.Body;
                continue;
            }
            if (statement is IfStatementSyntax conditional && ConditionalJump(type, conditional, write) is { } jump)
            {
                result.AddRange(jump);
                current = result;
                continue;
            }
            // Two loops over the same array, or the length of a list before its items
            if (i + 1 < statements.Count && ListOf(type, statement, statements[i + 1], write) is { } list)
            {
                current.Add(list);
                i++;
                continue;
            }
            if (Items(type, statements, i, write, out var used) is { } items)
            {
                current.Add(items);
                i += used - 1;
                continue;
            }
            current.AddRange(Parse(type, statement, write));
        }
        return result;
    }

    /// <summary>The offset a statement goes to: <c>br.Position = start + x;</c> or <c>bw.FillInt64("X", bw.Position - start);</c></summary>
    private static string Jump(StatementSyntax statement, bool write)
    {
        var text = Clean(statement);
        var match = write
            ? Regex.Match(text, @"^bw\.Fill(Int64|Int32|Varint)\(""(\w+)"", (\(int\))?\(?(bw\.Position|nameStart) - \w+\)?\);$")
            : Regex.Match(text, @"^br\.()(Position) = \w+ \+ (\w+);$");
        return match.Success ? (write ? match.Groups[2].Value : match.Groups[3].Value) : null;
    }

    private List<Op> ConditionalJump(Type type, IfStatementSyntax statement, bool write)
    {
        // Written only if it was read: a hook must know that, so the offset is kept
        if (write && Regex.Match(Clean(statement.Condition), @"\b(\w*Offset\w*) != 0L?\b") is { Success: true } read && Member(type, read.Groups[1].Value) is { } offset)
        {
            Kept.Add(offset);
            return null;
        }
        var body = statement.Statement is BlockSyntax block ? block.Statements.ToList() : [statement.Statement];
        var first = body.FindIndex(s => Jump(s, write) != null);
        if (first < 0)
            return null;
        var label = Jump(body[first], write);
        // Padding before the jump, for the same kinds
        var before = Block(type, body[..first], write);
        if (before.Any(op => !op.WriteOnly))
            return null;
        if (before.Count > 0)
        {
            var kinds = Kinds.Where(k => Holds(type, statement.Condition, k.Number, k.New) == true).Select(k => k.Name).ToList();
            before = [KindContainer(kinds, before, Clean(statement))];
        }
        var elseText = statement.Else == null ? null : Regex.Replace(Clean(statement.Else.Statement), @"^\{ | \}$", "");
        var op = new Op { Text = $"at({label})", Key = "at", Label = label, Condition = Clean(statement.Condition), Source = Clean(statement) };
        if (write ? !Regex.IsMatch(elseText ?? "", $@"^bw\.Fill\w+\(""{label}"", 0L?\);$") : elseText != null)
            return null;
        op.Body = Block(type, body[(first + 1)..], write);
        return [.. before, op];
    }

    /// <summary>Notes which offsets must be there, from the checks after them.</summary>
    private void Checks(List<Op> ops, StatementSyntax statement)
    {
        foreach (var check in ((BlockSyntax)statement).Statements)
        {
            var text = Clean(check);
            var required = Regex.Match(text, @"^if \((\w+) == 0\) throw");
            var conditional = Regex.Match(text, @"^if \(([\w.]+) \^ (\w+) != 0\) throw");
            var label = required.Success ? required.Groups[1].Value : conditional.Success ? conditional.Groups[2].Value : null;
            var offset = ops.FirstOrDefault(op => op.Is("offset") && op.Label == label);
            if (offset != null)
                offset.Condition = required.Success ? "" : conditional.Groups[1].Value;
            else
                ops.Add(Op.UnknownOf("Unless asserts are ignored: " + text));
        }
    }

    private Op ListOf(Type type, StatementSyntax first, StatementSyntax second, bool write)
    {
        var (a, b) = (Clean(first), Clean(second));
        if (write)
        {
            var count = Regex.Match(a, @"^bw\.Write(\w+)\((?:\(\w+\))?(\w+)\.(?:Count|Length)\);$");
            var items = Regex.Match(b, @"^bw\.Write(\w+)s\((\w+)\);$");
            if (count.Success && items.Success && count.Groups[2].Value == items.Groups[2].Value)
                return NameList(type, items.Groups[2].Value, count.Groups[1].Value, items.Groups[1].Value, a + " " + b)
                    ?? Op.Of($"list({Scalars[count.Groups[1].Value].Rust}, {Names.Snake(items.Groups[2].Value)})", a + " " + b);
            return null;
        }
        var length = Regex.Match(a, @"^\w+ (\w+) = br\.Read(\w+)\(\);$");
        var read = Regex.Match(b, @"^(\w+) = (?:new List<\w+>\()?br\.Read(\w+)s\((\w+)\)\)?;$");
        if (!length.Success || !read.Success || length.Groups[1].Value != read.Groups[3].Value)
            return null;
        Used.Add(Member(type, read.Groups[1].Value));
        Lists.Add(Member(type, read.Groups[1].Value));
        return NameList(type, read.Groups[1].Value, length.Groups[2].Value, read.Groups[2].Value, a + " " + b)
            ?? Op.Of($"list({Scalars[length.Groups[2].Value].Rust}, {Names.Snake(read.Groups[1].Value)})", a + " " + b);
    }

    /// <summary>A list of indices that stand for names.</summary>
    private Op NameList(Type type, string index, string count, string item, string source)
    {
        if (!References(type).TryGetValue(index, out var reference) || Member(type, reference.Member) is not { } member)
            return null;
        Used.Add(member);
        Lists.Add(member);
        return Op.Of($"ref_list({Scalars[count].Rust}, {Scalars[item].Rust}, {reference.List}, {Names.Snake(reference.Member)})", source);
    }

    /// <summary>A list of structs, whose length is somewhere before it.</summary>
    private Op Items(Type type, IReadOnlyList<StatementSyntax> statements, int i, bool write, out int used)
    {
        used = 1;
        var text = Clean(statements[i]);
        var next = i + 1 < statements.Count ? Clean(statements[i + 1]) : "";
        if (write)
        {
            var length = Regex.Match(text, @"^bw\.Write(\w+)\((?:\(\w+\))?(\w+)\.Count\);$");
            if (length.Success)
                return Op.Of($"count({Scalars[length.Groups[1].Value].Rust}, {Names.Snake(length.Groups[2].Value)})", text);
            var each = Regex.Match(text, @"^foreach \(\w+ (\w+) in (\w+)\) \1\.Write\(bw\);$");
            return each.Success ? Op.Of($"items({Names.Snake(each.Groups[2].Value)})", text) : null;
        }
        var count = Regex.Match(text, @"^\w+ (\w+) = br\.Read(\w+)\(\);$");
        if (count.Success && statements.Skip(i).Select(s => Regex.Match(Clean(s), $@"^(\w+) = new List<\w+>\({count.Groups[1].Value}\);$")).FirstOrDefault(m => m.Success) is { } list)
            return Op.Of($"count({Scalars[count.Groups[2].Value].Rust}, {Names.Snake(list.Groups[1].Value)})", text);
        var made = Regex.Match(text, @"^(\w+) = new List<(\w+)>\((\w+)\);$");
        if (!made.Success || !Regex.IsMatch(next, $@"^for \(int i = 0; i < {made.Groups[3].Value}; i\+\+\) {made.Groups[1].Value}\.Add\(new {made.Groups[2].Value}\(br\)\);$"))
            return null;
        used = 2;
        Used.Add(Member(type, made.Groups[1].Value));
        Lists.Add(Member(type, made.Groups[1].Value));
        return Op.Of($"items({Names.Snake(made.Groups[1].Value)})", text + " " + next);
    }

    private IEnumerable<Op> Parse(Type type, StatementSyntax statement, bool write)
    {
        var text = Clean(statement);
        switch (statement)
        {
            case BlockSyntax block:
                return Block(type, block.Statements, write);
            case IfStatementSyntax conditional:
                return If(type, conditional, write);
            case ForStatementSyntax loop:
                return Loop(type, loop, write);
            case SwitchStatementSyntax choice when Clean(choice.Expression) == "Type":
                if (Switch(type, choice, write) is { } cases)
                    return cases;
                break;
            case ExpressionStatementSyntax { Expression: InvocationExpressionSyntax call }:
                if ((write ? WriteCall(type, call) : ReadCall(type, null, call)) is { } one)
                    return [one];
                if (Call(type, call, write) is { } called)
                    return called;
                break;
            case ExpressionStatementSyntax { Expression: AssignmentExpressionSyntax assignment } when !write:
                if (Assignment(type, assignment) is { } assigned)
                    return [assigned];
                break;
            case LocalDeclarationStatementSyntax { Declaration.Variables: [{ Initializer.Value: { } value } variable] } when !write:
                if (Local(type, variable.Identifier.Text, value) is { } local)
                    return [local];
                break;
        }
        return [Op.UnknownOf(text)];
    }

    private IEnumerable<Op> If(Type type, IfStatementSyntax statement, bool write)
    {
        var condition = Clean(statement.Condition);
        // An id of its own
        if (write && Regex.Match(Clean(statement), @"^if \((\w+) != -1\) bw\.WriteInt32\(\1\); else bw\.WriteInt32\(id\);$") is { Success: true } id)
        {
            OwnIds.Add(id.Groups[1].Value);
            return [Op.Of($"own_id(i32, {Names.Snake(id.Groups[1].Value)})", Clean(statement), $"f:{id.Groups[1].Value}:4")];
        }

        if (Regex.IsMatch(condition, @"\bType |^Has\w+$"))
            return KindIf(type, statement, write, []) is { } kinds ? kinds : [Op.UnknownOf(Clean(statement))];

        var match = Regex.Match(condition, @"^[\w.]*[Vv]ersion (>=|>|<|<=|==) (\w+)$");
        var varint = Regex.Match(condition, @"^(!?)b[rw]\.VarintLong$");
        var test = match.Success ? $"version {match.Groups[1].Value} {match.Groups[2].Value}" : varint.Success ? varint.Groups[1].Value + "long" : null;
        if (test == null)
            return [Op.UnknownOf(Clean(statement))];
        var ops = new List<Op> { Container($"when({test})", Block(type, [statement.Statement], write), Clean(statement)) };
        if (statement.Else != null)
        {
            var opposite = match.Success
                ? $"version {match.Groups[1].Value switch { ">=" => "<", ">" => "<=", "<" => ">=", "<=" => ">", _ => "!=" }} {match.Groups[2].Value}"
                : varint.Groups[1].Value == "" ? "!long" : "long";
            ops.Add(Container($"when({opposite})", Block(type, [statement.Else.Statement], write), Clean(statement)));
        }
        return ops;
    }

    /// <summary>The kinds of the param being parsed, for conditions on them.</summary>
    public List<(string Name, long Number, object New)> Kinds { get; set; } = [];

    /// <summary>Steps that depend on the kind, as one container for each branch.</summary>
    private List<Op> KindIf(Type type, IfStatementSyntax statement, bool write, List<string> earlier)
    {
        var matching = Kinds.Where(k => !earlier.Contains(k.Name)).ToDictionary(k => k.Name, k => Holds(type, statement.Condition, k.Number, k.New));
        if (matching.Values.Any(v => v == null))
            return null;
        var kinds = matching.Where(k => k.Value == true).Select(k => k.Key).ToList();
        var ops = new List<Op> { KindContainer(kinds, Block(type, [statement.Statement], write), Clean(statement)) };
        earlier = [.. earlier, .. kinds];
        if (statement.Else?.Statement is IfStatementSyntax next)
        {
            if (KindIf(type, next, write, earlier) is not { } rest)
                return null;
            ops.AddRange(rest);
        }
        else if (statement.Else != null)
            ops.Add(KindContainer([.. Kinds.Select(k => k.Name).Except(earlier)], Block(type, [statement.Else.Statement], write), Clean(statement)));
        return ops;
    }

    private List<Op> Switch(Type type, SwitchStatementSyntax statement, bool write)
    {
        var ops = new List<Op>();
        var earlier = new List<string>();
        foreach (var section in statement.Sections.OrderBy(s => s.Labels.Any(l => l is DefaultSwitchLabelSyntax)))
        {
            var names = section.Labels.OfType<CaseSwitchLabelSyntax>().Select(l => Clean(l.Value).Split('.')[^1]).ToList();
            if (section.Labels.Any(l => l is DefaultSwitchLabelSyntax))
                names = [.. Kinds.Select(k => k.Name).Except(earlier)];
            else if (names.Except(Kinds.Select(k => k.Name)).Any())
                return null;
            earlier.AddRange(names);
            ops.Add(KindContainer(names, Block(type, [.. section.Statements.Where(s => s is not BreakStatementSyntax)], write), Clean(section)));
        }
        return ops;
    }

    private Op KindContainer(List<string> kinds, List<Op> body, string source)
    {
        var others = Kinds.Select(k => k.Name).Except(kinds).ToList();
        return Container(others.Count < kinds.Count ? $"unless_kind({string.Join(", ", others)})" : $"when_kind({string.Join(", ", kinds)})", body, source);
    }

    public static bool? Holds(Type type, ExpressionSyntax condition, long number, object instance)
    {
        switch (condition)
        {
            case ParenthesizedExpressionSyntax p:
                return Holds(type, p.Expression, number, instance);
            case BinaryExpressionSyntax b when b.OperatorToken.Text is "||" or "&&":
                if (Holds(type, b.Left, number, instance) is not { } left || Holds(type, b.Right, number, instance) is not { } right)
                    return null;
                return b.OperatorToken.Text == "||" ? left || right : left && right;
            case IdentifierNameSyntax name when Member(type, name.Identifier.Text) is PropertyInfo { SetMethod: null } property && property.PropertyType == typeof(bool):
                return (bool)property.GetValue(instance);
            case BinaryExpressionSyntax b when Clean(b.Left) == "Type":
                var kindType = type.GetProperty("Type", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public).PropertyType;
                if (!Enum.TryParse(kindType, Clean(b.Right).Split('.')[^1], out var other))
                    return null;
                var value = Convert.ToInt64(other);
                return b.OperatorToken.Text switch
                {
                    "==" => number == value, "!=" => number != value, "<" => number < value, "<=" => number <= value,
                    ">" => number > value, ">=" => number >= value, _ => null,
                };
            default:
                return null;
        }
    }

    private static Op Container(string text, List<Op> body, string source) => 
        new() { Text = text, Key = text, Body = body, Source = source, WriteOnly = body.Count > 0 && body.All(op => op.WriteOnly) };

    private IEnumerable<Op> Loop(Type type, ForStatementSyntax loop, bool write)
    {
        var match = Regex.Match(Clean(loop), @"^for \(int (\w+) = 0; \w+ < (\w+|\w+\.Length); (\w+\+\+|\+\+\w+)\)");
        var body = loop.Statement is BlockSyntax block ? block.Statements.ToList() : [loop.Statement];
        var ops = Block(type, body, write);
        if (match.Success && ops.Count > 0 && ops.All(op => op.Const != null) && int.TryParse(match.Groups[2].Value, out var count))
            return [Container($"repeat({count})", ops, Clean(loop))];
        // A loop over one array is that array
        if (match.Success && ops is [{ Unknown: false } op1] && op1.Label == "item:" + match.Groups[1].Value)
            return [new Op { Text = op1.Text, Key = op1.Key, Source = Clean(loop) }];
        // Items between constants
        var variable = "item:" + match.Groups[1].Value;
        if (match.Success && int.TryParse(match.Groups[2].Value, out count) && ops.All(op => op.Const != null || (op.Label == variable && op.Is("fields"))))
            return [Container($"repeat(i in {count})", [.. ops.Select(op => op.Const != null ? op : Op.Of($"item({op.Text[7..^1]}, i)", op.Source))], Clean(loop))];
        return [Op.UnknownOf(Clean(loop))];
    }

    // ---- Reading ----

    private Op Local(Type type, string name, ExpressionSyntax value)
    {
        if (Regex.Match(Clean(value), @"^\(MSB\.ShapeType\)br\.Read(\w+)\(\)$") is { Success: true } shape)
            return Op.Of($"{ShapeKind(type)}({Scalars[shape.Groups[1].Value].Rust}, shape)", Clean(value));
        var op = value is InvocationExpressionSyntax or CastExpressionSyntax ? ReadCall(type, new() { Local = name }, Uncast(value, out _)) : null;
        // The offsets of the head, which the jumps after it use
        if (op?.Ignored is { } ignored && ignored is "i64" or "i32" or "varint" && name.Contains("offset", StringComparison.OrdinalIgnoreCase))
            return new Op { Text = $"offset({name})", Key = "offset", Label = name, Source = op.Source };
        return op;
    }

    private string ShapeKind(Type type) => source.Text(type, "Shape").Contains("does not support composite shapes") ? "simple_shape_kind" : "shape_kind";

    private static ExpressionSyntax Uncast(ExpressionSyntax e, out string cast)
    {
        cast = null;
        while (e is CastExpressionSyntax or ParenthesizedExpressionSyntax)
        {
            if (e is CastExpressionSyntax c)
            {
                cast ??= c.Type.ToString();
                e = c.Expression;
            }
            else
                e = ((ParenthesizedExpressionSyntax)e).Expression;
        }
        return e;
    }

    private Op Assignment(Type type, AssignmentExpressionSyntax assignment)
    {
        var text = Clean(assignment);
        var target = Parse(type, assignment.Left);
        var right = Uncast(assignment.Right, out _);
        if (target == null)
            return null;
        if (target.Member != null)
            Used.Add(target.Member);

        if (target.Member != null && target.Member.Name.Contains("Offset") && Clean(right) is "br.ReadInt64()" or "br.ReadInt32()" or "br.ReadVarint()"
            && target.Member is FieldInfo or PropertyInfo { GetMethod.IsPublic: false })
            return new Op { Text = $"offset({target.Member.Name})", Key = "offset", Label = target.Member.Name, Source = text };

        // X = br.AssertInt32([0, 1]) == 1
        if (right is BinaryExpressionSyntax { RawKind: (int)SyntaxKind.EqualsExpression } equals && Clean(equals.Right) == "1" && target.Member != null)
        {
            var match = Regex.Match(Clean(equals.Left), @"^br\.Assert(\w+)\((\[0, 1\]|new \w+\[\d?\] ?\{ ?0, 1 ?\}|0, 1)\)$");
            return match.Success ? Op.Of($"flag({Scalars[match.Groups[1].Value].Rust}, {Names.Snake(target.Member.Name)})", text) : null;
        }
        // X = new Struct(br)
        if (right is ObjectCreationExpressionSyntax { ArgumentList.Arguments: [{ } first, ..] } created && Clean(first) == "br" && target.Member != null)
            return target.Item == null
                ? Op.Of($"nested({Names.Snake(target.Member.Name)})", text)
                : new Op { Text = $"nested({Names.Snake(target.Member.Name)})", Key = $"nested({Names.Snake(target.Member.Name)})", Label = "item:" + target.Item, Source = text };
        // Shape = MSB.Shape.Create(shapeType), whose number is a step of its own
        if (text == "Shape = MSB.Shape.Create(shapeType)")
            return new Op { Text = "", Key = "", Source = text };
        // Arrays that a loop then fills
        if (right is ArrayCreationExpressionSyntax { Initializer: null } array && target.Member != null
            && array.Type.RankSpecifiers[0].Sizes[0] is LiteralExpressionSyntax size)
        {
            Lengths[target.Member] = (int)size.Token.Value;
            return new Op { Text = "", Key = "", Source = text };
        }
        return right is InvocationExpressionSyntax call ? ReadCall(type, target, call) : null;
    }

    private Op ReadCall(Type type, Value target, ExpressionSyntax expression)
    {
        if (expression is not InvocationExpressionSyntax { Expression: MemberAccessExpressionSyntax { Expression: IdentifierNameSyntax { Identifier.Text: "br" } } access } call)
            return null;
        var source = Clean(call.Parent is ExpressionStatementSyntax or null ? call : call.FirstAncestorOrSelf<StatementSyntax>() ?? (CSharpSyntaxNode)call);
        var name = access.Name.Identifier.Text;
        var args = call.ArgumentList.Arguments.Select(a => a.Expression).ToList();

        if (name == "AssertPattern")
            return Pattern(args, source);
        if (name is "ReadUTF16" or "ReadShiftJIS" or "ReadASCII" && args.Count == 0 && target?.Member != null)
            return Text(target.Member, name[4..], source);
        if (name is "ReadVarint")
            return target?.Local != null ? new Op { Text = "?", Key = "?", Ignored = "varint", Source = source } : null;
        if (name == "ReadMapIDBytes" && Clean(args[0]) == "4" && target?.Member != null)
        {
            Lengths[target.Member] = 4;
            return Op.Of($"map_id({Names.Snake(target.Member.Name)})", source);
        }
        if (name.StartsWith("Assert"))
            return Assert(type, target, name[6..], args, source);

        var match = Regex.Match(name, @"^ReadEnum(8|16|32)$");
        if (match.Success)
        {
            var generic = Clean(((GenericNameSyntax)access.Name).TypeArgumentList.Arguments[0]);
            if (generic.EndsWith("ShapeType"))
                return Op.Of($"{ShapeKind(type)}(u{match.Groups[1].Value}, shape)", source);
            var rust = "u" + match.Groups[1].Value;
            return target?.Member != null ? Op.Of($"named({rust}, {Names.Snake(target.Member.Name)})", source, FieldKey(target.Member, int.Parse(match.Groups[1].Value) / 8)) : null;
        }

        name = name[4..];
        if (args.Count == 1 && name.EndsWith('s') && Scalars.TryGetValue(name[..^1], out var element) && target?.Member != null && target.Item == null)
        {
            if (args[0] is not LiteralExpressionSyntax { Token.Value: int length })
                return null;
            Lengths[target.Member] = length;
            return Field(type, target.Member, element.Rust, element.Size, source);
        }
        if (args.Count != 0)
            return null;
        if (Scalars.TryGetValue(name, out var scalar))
        {
            if (target?.Member == null)
                return new Op { Text = "?", Key = "?", Ignored = scalar.Rust, Source = source };
            var op = Field(type, target.Member, scalar.Rust, scalar.Size, source);
            if (op != null && target.Item != null)
                op.Label = "item:" + target.Item;
            return target.Item == null || !int.TryParse(target.Item, out var index) ? op
                : Op.Of($"item({scalar.Rust}, {Names.Snake(target.Member.Name)}, {index})", source);
        }
        if (name is "Vector2" or "Vector3" or "Vector4" && target?.Member != null)
            return Op.Of($"fields({Names.Snake(target.Member.Name)})", source, $"v:{target.Member.Name}:{name}");
        if (name is "RGBA" or "ARGB" or "BGRA" or "ABGR" or "RGB" && target?.Member != null)
            return Op.Of($"color({name}, {Names.Snake(target.Member.Name)})", source);
        return null;
    }

    private static string FieldKey(MemberInfo member, int size) => $"f:{member.Name}:{size}";

    /// <summary>A number or an array of them.</summary>
    private Op Field(Type type, MemberInfo member, string rust, int size, string source)
    {
        var key = FieldKey(member, size);
        var name = Names.Snake(member.Name);
        if (References(type).TryGetValue(member.Name, out var reference))
        {
            if (Member(type, reference.Member) is { } named)
            {
                Used.Add(named);
                if (Lengths.TryGetValue(member, out var length))
                    Lengths[named] = length;
            }
            var text = $"refs({rust}, {reference.List}, {Names.Snake(reference.Member)})";
            // An index others can see is a field of its own
            if (member is PropertyInfo { GetMethod.IsPublic: true })
                text = $"shown_refs({rust}, {reference.List}, {Names.Snake(reference.Member)}, {name})";
            return Op.Of(reference.SubType ? text.Replace("refs(", "refs_in(") : text, source, key);
        }
        if (member.Name == "InstanceCount")
            return Op.Of($"instances({rust})", source, key);
        var own = TypeOf(member);
        own = own.IsArray ? own.GetElementType() : own.IsGenericType ? own.GetGenericArguments()[0] : own;
        var enumeration = own.IsEnum;
        own = enumeration ? own.GetEnumUnderlyingType() : own;
        var ownRust = RustScalar(own);
        if (ownRust == null)
            return null;
        // Signed or not makes no difference to the file
        var same = ownRust == rust || (ownRust[0] is 'i' or 'u' && rust[0] is 'i' or 'u' && ownRust[1..] == rust[1..]);
        return Op.Of(same ? $"fields({name})" : $"cast({rust}, {name})", source, key);
    }

    private static Op Text(MemberInfo member, string encoding, string source)
    {
        var format = encoding switch { "UTF16" => "utf16", "ShiftJIS" => "shift_jis", _ => "ascii" };
        return Op.Of(member.Name == "Name" ? $"name({format})" : $"text({format}, {Names.Snake(member.Name)})", source);
    }

    private Op Assert(Type type, Value target, string name, List<ExpressionSyntax> args, string source)
    {
        if (name == "Varint" && args is [{ } only] && Parse(type, only) is { Constant: { } varint })
            return Op.Of($"consts(varint: {varint})", source);
        if (!Scalars.TryGetValue(name, out var scalar))
            return null;
        var options = new List<string>();
        foreach (var arg in args)
        {
            switch (arg)
            {
                case CollectionExpressionSyntax list:
                    foreach (var element in list.Elements)
                        options.Add((element as ExpressionElementSyntax) is { } e ? Parse(type, e.Expression)?.Constant : null);
                    break;
                case ArrayCreationExpressionSyntax { Initializer: null } array when array.Type.RankSpecifiers[0].Sizes[0] is LiteralExpressionSyntax { Token.Value: int count }:
                    options.AddRange(Enumerable.Repeat("0", count));
                    break;
                case ArrayCreationExpressionSyntax { Initializer: { } initializer }:
                    options.AddRange(initializer.Expressions.Select(e => Parse(type, e)?.Constant));
                    break;
                default:
                    var value = Parse(type, arg);
                    if (value is { Kind: true })
                        return Op.Of($"kind({scalar.Rust})", source);
                    options.Add(value?.Constant);
                    break;
            }
        }
        options = [.. options.Distinct()];
        if (options.Contains(null) || options.Count == 0)
            return null;
        if (target?.Member != null)
            return Op.Of($"one_of({scalar.Rust}, {Names.Snake(target.Member.Name)}, [{string.Join(", ", options.Select(o => Number(scalar.Rust, o)))}])", source,
                FieldKey(target.Member, scalar.Size));
        if (options.Count > 1)
            return new Op { Text = $"any_of({scalar.Rust}, [{string.Join(", ", options.Select(o => Number(scalar.Rust, o)))}]", Key = "?", Ignored = scalar.Rust, Source = source };
        return Constant(scalar.Rust, scalar.Size, options[0], source);
    }

    private static string Number(string rust, string value) =>
        rust == "bool" ? (value == "0" ? "false" : "true") : rust[0] == 'f' && !value.Contains('.') && !value.Contains('E') ? value + ".0" : value;

    private static Op Constant(string rust, int size, string value, string source)
    {
        var bytes = new byte[8];
        if (rust == "f32")
            BinaryPrimitives.WriteSingleLittleEndian(bytes, float.Parse(value, CultureInfo.InvariantCulture));
        else if (rust == "f64")
            BinaryPrimitives.WriteDoubleLittleEndian(bytes, double.Parse(value, CultureInfo.InvariantCulture));
        else
        {
            var number = Int128.Parse(value, CultureInfo.InvariantCulture);
            BinaryPrimitives.WriteUInt64LittleEndian(bytes, unchecked((ulong)number));
            // 0xFFFFFFFF where an int is written
            if (rust[0] == 'i' && number > (Int128.One << (size * 8 - 1)) - 1)
                value = (number - (Int128.One << (size * 8))).ToString();
        }
        bytes = bytes[..size];
        return new Op { Text = "consts", Key = "c:" + Convert.ToHexString(bytes), Const = (rust, Number(rust, value), bytes), Source = source };
    }

    private Op Pattern(List<ExpressionSyntax> args, string source)
    {
        if (args is not [LiteralExpressionSyntax { Token.Value: int length } size, LiteralExpressionSyntax { Token.Value: int value } fill])
            return null;
        return new Op
        {
            Text = $"pattern({size}, {(fill.ToString().StartsWith("0x") ? fill : value.ToString("X2").Insert(0, "0x"))})",
            Key = "c:" + Convert.ToHexString(Enumerable.Repeat((byte)value, length).ToArray()),
            Const = ("pattern", null, Enumerable.Repeat((byte)value, length).ToArray()),
            Source = source,
        };
    }

    // ---- Writing ----

    private Op WriteCall(Type type, InvocationExpressionSyntax call)
    {
        if (call.Expression is not MemberAccessExpressionSyntax { Expression: IdentifierNameSyntax { Identifier.Text: "bw" } } access)
            return null;
        return WriteOne(type, call, access.Name.Identifier.Text, [.. call.ArgumentList.Arguments.Select(a => a.Expression)]);
    }

    private Op WriteOne(Type type, InvocationExpressionSyntax call, string name, List<ExpressionSyntax> args)
    {
        var source = Clean(call);
        if (name is "ReserveInt64" or "ReserveInt32" or "ReserveVarint" && args is [LiteralExpressionSyntax { Token.Value: string label }])
            return new Op { Text = $"offset({label})", Key = "offset", Label = label, Source = source };
        if (name == "Pad" && args.Count == 1)
        {
            var size = Clean(args[0]) == "bw.VarintSize" ? "varint" : Parse(type, args[0])?.Constant;
            return size == null ? null : new Op { Text = $"align({size})", Key = $"align({size})", WriteOnly = true, Source = source };
        }
        if (name == "WritePattern")
            return Pattern(args, source);
        if (!name.StartsWith("Write") || args.Count == 0)
            return null;
        name = name[5..];

        if (name is "UTF16" or "ShiftJIS" or "ASCII")
        {
            if (args.Count != 2 || Clean(args[1]) != "true")
                return null;
            var reambiguate = Regex.Match(Clean(args[0]), @"^MSB\.ReambiguateName\((\w+)\)$");
            var member = Member(type, reambiguate.Success ? reambiguate.Groups[1].Value : Clean(args[0]));
            if (member == null)
                return null;
            var text = Text(member, name, source);
            // A name whose number at the end stays
            if (member.Name == "Name" && !reambiguate.Success)
                text.Text = text.Text.Replace("name(", "raw_name(");
            return text;
        }

        if (args.Count != 1)
            return null;
        var value = Parse(type, args[0]);
        if (value == null)
            return null;
        if (name == "Varint" && value.Constant != null)
            return Op.Of($"consts(varint: {value.Constant})", source);

        if (value.Member != null && value.Item == null && name.EndsWith('s') && Scalars.TryGetValue(name[..^1], out var element))
            return Field(type, value.Member, element.Rust, element.Size, source);
        if (value.Member != null && name is "Vector2" or "Vector3" or "Vector4")
            return Op.Of($"fields({Names.Snake(value.Member.Name)})", source, $"v:{value.Member.Name}:{name}");
        if (value.Member != null && name == "MapIDBytes")
            return Op.Of($"map_id({Names.Snake(value.Member.Name)})", source);
        if (value.Member != null && name is "RGBA" or "ARGB" or "BGRA" or "ABGR" or "RGB")
            return Op.Of($"color({name}, {Names.Snake(value.Member.Name)})", source);
        if (!Scalars.TryGetValue(name, out var scalar))
            return null;
        if (value.Constant != null)
            return Constant(scalar.Rust, scalar.Size, value.Constant, source);
        if (value.Kind)
            return Op.Of($"kind({scalar.Rust})", source);
        if (value.Id)
            return Op.Of($"id({scalar.Rust})", source);
        if (value.Local == "shapeType")
            return Op.Of($"{ShapeKind(type)}({scalar.Rust}, shape)", source);
        if (value.Member == null)
            return null;
        if (value.Flag)
            return Op.Of($"flag({scalar.Rust}, {Names.Snake(value.Member.Name)})", source);
        if (value.Item != null && int.TryParse(value.Item, out var index))
            return Op.Of($"item({scalar.Rust}, {Names.Snake(value.Member.Name)}, {index})", source);
        var op = Field(type, value.Member, scalar.Rust, scalar.Size, source);
        if (op != null && value.Item != null)
            op.Label = "item:" + value.Item;
        return op;
    }

    // ---- Calls of other methods ----

    private IEnumerable<Op> Call(Type type, InvocationExpressionSyntax call, bool write)
    {
        var text = Clean(call);
        var prefix = write ? "Write" : "Read";
        var argument = write ? "bw" : "br";

        var nested = Regex.Match(text, $@"^(\w+)(\[(\w+)\])?\.{prefix}\({argument}(, \w+)?\)$");
        if (nested.Success && Member(type, nested.Groups[1].Value) is { } member)
            return [new Op { Text = $"nested({Names.Snake(member.Name)})", Key = $"nested({Names.Snake(member.Name)})", Source = text,
                Label = nested.Groups[3].Success ? "item:" + nested.Groups[3].Value : null }];
        if (Regex.IsMatch(text, $@"^Shape\.{prefix}ShapeData\({argument}\)$"))
            return [Op.Of("shape_data(shape)", text)];

        var inherited = Regex.Match(text, $@"^base\.({prefix}\w+)\({argument}(, \w+)?\)$");
        if (inherited.Success && source.Inherited(type.BaseType, inherited.Groups[1].Value) is ({ } owner, { } baseMethod))
            return Block(owner, Source.Statements(baseMethod), write);

        var own = Regex.Match(text, $@"^{prefix}(\w+)\({argument}(, \w+)?\)$");
        if (!own.Success || source.Inherited(type, prefix + own.Groups[1].Value) is not ({ } declaring, { } method))
            return null;
        if (method.Modifiers.Any(m => m.Text is "virtual" or "abstract" or "override"))
            return [Op.Of($"section({Names.Snake(own.Groups[1].Value)})", text)];
        return Block(declaring, Source.Statements(method), write);
    }
}
