using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;

namespace Smithbox.Parity.MsbTables;

/// <summary>Writes the module of a param.</summary>
public sealed class Emit(Source source, Layout layout, Generator generator, Generator.Param param, Report report, HashSet<string> unique)
{
    private const int Width = 118;
    private const BindingFlags Public = BindingFlags.Instance | BindingFlags.Public;

    private readonly StringBuilder _structs = new();
    private readonly List<Type> _enums = [];
    private readonly HashSet<Type> _done = [];
    private readonly HashSet<string> _imports = [];

    /// <summary>Fields that steps read and write as they are, so not the offsets that only say where something is.</summary>
    private readonly HashSet<string> _plain = [.. Generator.Flat(param.Head.Sections[0].Ops.Concat(param.Kinds.SelectMany(k => k.Layout.Sections.SelectMany(s => s.Ops))))
        .Where(op => op.Is("fields") || op.Is("cast")).SelectMany(op => op.Text[(op.Text.IndexOf('(') + 1)..^1].Split(", "))];

    /// <summary>Enums whose values are checked when read.</summary>
    private readonly HashSet<string> _named = [.. Generator.Flat(param.Kinds.SelectMany(k => k.Layout.Sections.SelectMany(s => s.Ops)))
        .Where(op => op.Is("named")).Select(op => op.Text[(op.Text.IndexOf(',') + 2)..^1])];

    private static string FullName(Type type) => type.FullName;

    // ---- Fields ----

    private sealed record Field(MemberInfo Member, string Type, string Default, string Access, bool IsNull = false);

    /// <summary>The public properties in the order of their declarations, then the hidden state that reaches the file.</summary>
    private List<Field> Fields(object instance, Func<Type, bool> declaring)
    {
        var type = instance.GetType();
        var fields = new List<Field>();
        foreach (var property in type.GetProperties(Public).Where(p => p.GetIndexParameters().Length == 0 && declaring(p.DeclaringType)).OrderBy(p => p.MetadataToken))
        {
            var backed = property.DeclaringType.GetField($"<{property.Name}>k__BackingField", BindingFlags.Instance | BindingFlags.NonPublic) != null;
            if (property.GetSetMethod(true) == null && !backed)
            {
                report.Add(type, $"{property.Name} is computed, so it is left out");
                continue;
            }
            var member = Declared(property);
            fields.Add(new(member, RustType(member, property.PropertyType, property.GetValue(instance)), Value(member, property.PropertyType, property.GetValue(instance)),
                property.GetSetMethod() != null ? "" : property.GetSetMethod(true) == null ? " (read_only)" : " (private_set)"));
        }
        for (var t = type; t != null && t != typeof(object); t = t.BaseType)
        {
            if (!declaring(t))
                continue;
            foreach (var member in layout.Used.Where(m => m.DeclaringType == t && m is FieldInfo or PropertyInfo { GetMethod.IsPublic: false }).ToList())
            {
                if (layout.References(type).ContainsKey(member.Name) || member.Name is "InstanceCount" || (member.Name.Contains("Offset") && !layout.Kept.Contains(member) && !_plain.Contains(Names.Snake(member.Name))))
                    continue;
                var (memberType, value) = member is PropertyInfo p ? (p.PropertyType, p.GetValue(instance)) : (((FieldInfo)member).FieldType, ((FieldInfo)member).GetValue(instance));
                fields.Add(new(member, RustType(member, memberType, value), Value(member, memberType, value), " (hidden)"));
            }
        }
        return fields;
    }

    private static MemberInfo Declared(PropertyInfo property) => property.DeclaringType.GetProperty(property.Name, Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly);

    private bool IsReference(MemberInfo member) => layout.References(member.DeclaringType).Values.Any(r => r.Member == member.Name);

    /// <summary>Whether an array has a length of its own in every object.</summary>
    private bool IsList(MemberInfo member, object value) => layout.Lists.Contains(member) || (value == null && !layout.Lengths.ContainsKey(member));

    private int Length(MemberInfo member, object value)
    {
        var length = (value as Array)?.Length;
        if (!layout.Lengths.TryGetValue(member, out var read))
        {
            if (length == null)
                report.Add(member.DeclaringType, $"{member.Name} has no known length");
            return length ?? 0;
        }
        if (length != read)
            report.Add(member.DeclaringType, $"a new {member.Name} has {length?.ToString() ?? "no"} items, but {read} in the file");
        return read;
    }

    private string RustType(MemberInfo member, Type type, object value)
    {
        if (type == typeof(string))
            return value == null || IsReference(member) ? "Option<String>" : "String";
        if (type.IsArray && !IsList(member, value))
            return $"[{Element(member, type.GetElementType())}; {Length(member, value)}]";
        if (type.IsArray)
            return $"Vec<{Element(member, type.GetElementType())}>";
        if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(List<>))
            return $"Vec<{Element(member, type.GetGenericArguments()[0])}>";
        return Element(member, type);
    }

    private string Element(MemberInfo member, Type type)
    {
        if (type == typeof(string))
            return "Option<String>";
        if (type.IsEnum)
        {
            if (!_enums.Contains(type))
                _enums.Add(type);
            return type.Name;
        }
        switch (type.Name)
        {
            case "SByte": return "i8";
            case "Byte": return "u8";
            case "Int16": return "i16";
            case "UInt16": return "u16";
            case "Int32": return "i32";
            case "UInt32": return "u32";
            case "Int64": return "i64";
            case "UInt64": return "u64";
            case "Single": return "f32";
            case "Double": return "f64";
            case "Boolean": return "bool";
            case "Vector2" or "Vector3" or "Vector4" or "Color":
                _imports.Add($"sb_io::{type.Name}");
                return type.Name;
            case "Shape":
                _imports.Add("crate::Shape");
                return "Shape";
        }
        if (type.IsClass && type.DeclaringType != null)
        {
            Struct(type);
            return type.Name;
        }
        report.Add(member.DeclaringType, $"{member.Name} has a type that isn't known: {type}");
        return type.Name;
    }

    private string Value(MemberInfo member, Type type, object value)
    {
        if (type == typeof(string))
        {
            var optional = value == null || IsReference(member);
            return value == null ? "None" : optional ? $"Some({Text((string)value)})" : Text((string)value);
        }
        if (type.IsArray && !IsList(member, value))
        {
            var length = layout.Lengths.GetValueOrDefault(member, (value as Array)?.Length ?? 0);
            var element = type.GetElementType();
            var items = value is Array array && array.Length == length ? array.Cast<object>().ToList() : [.. Enumerable.Range(0, length).Select(_ => element.IsValueType ? Activator.CreateInstance(element) : null)];
            if (element == typeof(string) || (element.IsClass && element != typeof(string)))
                return items.All(i => i == null) || element != typeof(string) ? length > 0 && element == typeof(string) ? $"[const {{ None }}; {length}]" : "Default::default()"
                    : $"[{string.Join(", ", items.Select(i => i == null ? "None" : $"Some({Text((string)i)})"))}]";
            var texts = items.Select(i => Item(element, i)).ToList();
            return texts.Distinct().Count() == 1 ? $"[{texts[0]}; {length}]" : $"[{string.Join(", ", texts)}]";
        }
        if (type.IsArray || typeof(IList).IsAssignableFrom(type))
        {
            if (value == null)
                report.Add(member.DeclaringType, $"a new one has no {member.Name}");
            var items = ((value as IEnumerable)?.Cast<object>() ?? []).Select(i => Item(i.GetType(), i)).ToList();
            return items.Count == 0 ? "Vec::new()" : $"vec![{string.Join(", ", items)}]";
        }
        return Item(type, value, member);
    }

    private static string Text(string text) => text == "" ? "String::new()" : $"String::from({Names.Quote(text)})";

    private string Item(Type type, object value, MemberInfo member = null)
    {
        switch (value)
        {
            case null:
                report.Add(member?.DeclaringType ?? type, $"a new one has no {member?.Name}, but it always has one here");
                return $"{type.Name}::default()";
            case float f:
                return Float(f);
            case double d:
                return d.ToString("0.0###############", CultureInfo.InvariantCulture);
            case bool b:
                return b ? "true" : "false";
            case Vector2 v:
                return $"Vector2::new({Float(v.X)}, {Float(v.Y)})";
            case Vector3 v:
                return $"Vector3::new({Float(v.X)}, {Float(v.Y)}, {Float(v.Z)})";
            case Vector4 v:
                return $"Vector4::new({Float(v.X)}, {Float(v.Y)}, {Float(v.Z)}, {Float(v.W)})";
            case Color c:
                return $"Color {{ r: {c.R}, g: {c.G}, b: {c.B}, a: {c.A} }}";
        }
        if (type.IsEnum)
        {
            // The reader refuses values that have no name
            if (member != null && _named.Contains(Names.Snake(member.Name)) && !Enum.IsDefined(type, value))
            {
                var first = type.GetFields(BindingFlags.Public | BindingFlags.Static)[0].GetValue(null);
                report.Add(member.DeclaringType, $"a new {member.Name} is {value}, which can't be read again. It is {first} here");
                value = first;
            }
            return $"{type.Name}({Convert.ToInt64(value)})";
        }
        if (type.IsPrimitive)
            return ((IConvertible)value).ToString(CultureInfo.InvariantCulture);
        if (type.Name == "Shape")
            return $"Shape::{value.GetType().Name} {{}}";
        return $"{type.Name}::default()";
    }

    private static string Float(float value)
    {
        if (!float.IsFinite(value))
            return float.IsNaN(value) ? "f32::NAN" : value > 0 ? "f32::INFINITY" : "f32::NEG_INFINITY";
        var text = value.ToString("R", CultureInfo.InvariantCulture);
        return text.Contains('.') || text.Contains('E') ? text.Replace("E+", "e").Replace("E", "e") : text + ".0";
    }

    private void Doc(StringBuilder text, string indent, string summary)
    {
        if (summary == null)
            return;
        var line = "";
        foreach (var word in summary.Split(' '))
        {
            if (line.Length + word.Length + indent.Length + 5 > Width)
            {
                text.Append($"{indent}/// {line}\n");
                line = "";
            }
            line += line == "" ? word : " " + word;
        }
        text.Append($"{indent}/// {line}\n");
    }

    private string Attributes(MemberInfo member)
    {
        var attributes = new List<string>();
        foreach (var data in member.GetCustomAttributesData().Where(a => a.AttributeType.Namespace?.StartsWith("System") != true))
        {
            string Argument(CustomAttributeTypedArgument a) => a.Value switch
            {
                Type type => Names.Quote(FullName(type)),
                Enum or string or bool => Names.Quote(a.Value.ToString()),
                _ when a.ArgumentType.IsEnum => Names.Quote(Enum.GetName(a.ArgumentType, a.Value) ?? a.Value.ToString()),
                _ => Names.Quote(Convert.ToString(a.Value, CultureInfo.InvariantCulture)),
            };
            var args = data.Constructor.GetParameters().Zip(data.ConstructorArguments)
                .Select(a => (char.ToUpperInvariant(a.First.Name[0]) + a.First.Name[1..], Argument(a.Second)))
                .Concat(data.NamedArguments.Select(a => (a.MemberName, Argument(a.TypedValue))))
                .Select(a => $"{a.Item1} = {a.Item2}").ToList();
            attributes.Add(data.AttributeType.Name.Replace("Attribute", "") + (args.Count == 0 ? "" : $"({string.Join(", ", args)})"));
        }
        return attributes.Count == 0 ? "" : $" [{string.Join(", ", attributes)}]";
    }

    private void WriteFields(StringBuilder text, List<Field> fields)
    {
        foreach (var field in fields)
        {
            Doc(text, "        ", source.Summary(field.Member.DeclaringType, field.Member.Name));
            var attributes = Attributes(field.Member);
            var start = $"        {Names.Snake(field.Member.Name)} {Names.Quote(field.Member.Name)}{field.Access}";
            start += (start.Length + attributes.Length + 1 > Width ? "\n           " : "") + attributes + ":";
            var end = $" {field.Type} = {field.Default},";
            text.Append(start.Length - start.LastIndexOf('\n') + end.Length <= Width ? start + end : start + "\n           " + end).Append('\n');
        }
    }

    /// <summary>Keeps values the C# reads but doesn't store, and writes as a constant, in hidden fields.</summary>
    private static void WriteIgnored(StringBuilder text, IEnumerable<Op> ops)
    {
        var count = 0;
        foreach (var op in Generator.Flat(ops).Where(op => op.Is("ignored")).ToList())
        {
            var parts = op.Text[8..^1].Split(": ");
            var (type, value) = (parts[0], parts[1]);
            var name = $"ignored{++count}";
            text.Append($"        /// Lost by the C#, which always writes {value}.\n        {name} \"Ignored{count}\" (hidden): {type} = {value},\n");
            op.Text = $"fields({name})";
        }
    }

    private static string TrimOption(string type) => type.StartsWith("Option<") ? type[7..^1] : type;

    /// <summary>Keeps what the C# loses of data it knows nothing of.</summary>
    private void WriteRest(StringBuilder text, Generator.Kind kind)
    {
        var data = kind.Layout.Sections.FirstOrDefault(s => s.Section == "type_data").Ops;
        if (data == null)
            return;
        var empty = data.Count == 0 && param.Entry.Name == "Event";
        // Offsets that nothing is read from. The hook has to read it
        var offsets = data.Any(op => op.Is("offset")) && data.All(op => op.Text != "at") && data.Any(op => op.Is("hook"));
        if (!empty && !offsets)
            return;
        text.Append($"        /// Data that isn't known, as it is in the file.\n        rest \"Rest\" (hidden): Vec<u8> = Vec::new(),\n");
        if (empty)
            data.Add(Op.Of("rest(rest)", ""));
    }

    // ---- Types ----

    /// <summary>A struct that entries have, with its layout.</summary>
    private void Struct(Type type)
    {
        if (!_done.Add(type))
            return;
        var reader = source.Reader(type);
        var writer = source.Method(type, "Write");
        if (reader == null || writer == null)
        {
            report.Add(type, "has no reader or writer that can be found");
            return;
        }
        var ops = generator.Merged(type, Names.Snake(type.Name), layout.Body(type, reader, false), layout.Body(type, writer, true));
        var text = new StringBuilder("\nstructs! {\n");
        Doc(text, "    ", source.Summary(type));
        text.Append($"    pub struct {type.Name} as {Names.Quote(FullName(type))} {{\n");
        var instance = Activator.CreateInstance(type, true);
        var fields = Fields(instance, _ => true);
        WriteFields(text, fields);
        WriteIgnored(text, ops);
        text.Append("    }\n}\n");
        text.Append($"\nlayout! {{\n    {type.Name} {{\n");
        Ops(text, [.. Unread(type, fields, instance), .. ops], 2);
        text.Append("    }\n}\n");
        _structs.Append(text);
    }

    /// <summary>Steps for the properties that aren't in the file, if reading leaves them different from a new object.</summary>
    private List<Op> Unread(Type type, List<Field> fields, object instance)
    {
        var ops = new List<Op>();
        foreach (var field in fields.Where(f => f.IsNull || !layout.Used.Contains(f.Member)))
        {
            var member = Layout.TypeOf(field.Member);
            if (field.IsNull)
            {
                report.Add(type, $"{field.Member.Name} isn't in the file, and is None in what was read, but not in a new one");
                ops.Add(Op.Of($"unread({Names.Snake(field.Member.Name)} = None)", ""));
                continue;
            }
            var initial = source.HasInitializer(field.Member.DeclaringType, field.Member.Name);
            var value = initial ? field.Default : member == typeof(string) ? field.Type == "String" ? "String::new()" : "None"
                : member.IsValueType ? Item(member, Activator.CreateInstance(member)) : field.Default;
            report.Add(type, $"{field.Member.Name} isn't in the file{(value == field.Default ? "" : $", and is {value} in what was read, but {field.Default} in a new one")}");
            if (value != field.Default)
                ops.Add(Op.Of($"unread({Names.Snake(field.Member.Name)} = {value})", ""));
        }
        return ops;
    }

    public string Module()
    {
        var name = param.Entry.Name;
        var head = param.Head.Sections[0].Ops;
        var sections = generator.SectionNames(param);

        // The common fields must come first in every kind, as they do in the struct
        var common = Fields(param.Kinds[0].New, t => t.IsAssignableFrom(param.Entry));
        foreach (var kind in param.Kinds)
        {
            var all = kind.Type.GetProperties(Public).Where(p => p.GetIndexParameters().Length == 0).OrderBy(p => p.MetadataToken).ToList();
            if (all.SkipWhile(p => p.DeclaringType.IsAssignableFrom(param.Entry)).Any(p => p.DeclaringType.IsAssignableFrom(param.Entry)))
                report.Add(kind.Type, "its own properties come before some that all entries have");
        }

        var text = new StringBuilder("\nentries! {\n");
        var named = Generator.Flat(head).Any(op => op.Is("name") || op.Is("raw_name"));
        var names = Generator.Flat(head).FirstOrDefault(op => op.Is("name") || op.Is("raw_name"))?.Text ?? "name(utf16)";
        var encoding = names.Contains("shift_jis") ? "ShiftJis" : names.Contains("ascii") ? "Ascii" : "Utf16";
        var (paramName, version) = generator.ParamName(param.Type);
        // Entries begin with offsets. Mostly the first is that of the name
        var before = head.TakeWhile(op => op.Is("offset") && op.Label != "name").Count();
        if (named && !(head.ElementAtOrDefault(before) is { Label: "name" } first && first.Is("offset")))
            throw new NotSupportedException($"{param.Entry} doesn't begin with offsets up to that of the name");
        text.Append($"    {generator.ParamId(param)} {Names.Quote(paramName)} version {version}, names {encoding} {(!named ? "none" : unique.Contains(param.Property) ? "unique" : "as_is")}{(named && before > 0 ? $" offset {before}" : "")},\n");
        text.Append($"    kind{generator.KindAt(param)};\n");
        text.Append($"    label |v| {Label()};\n\n");
        Doc(text, "    ", source.Summary(param.Entry));
        text.Append($"    pub struct {name} as {Names.Quote(FullName(param.Entry))} {{\n");
        WriteFields(text, common);
        WriteIgnored(text, head);
        if (head.Any(op => op.Text == "at" && Generator.CanMiss(param, op)))
            text.Append("        /// Which blocks the file lacked, as `Entry::missing_blocks` says.\n        missing_blocks \"MissingBlocks\" (hidden): i64 = 0,\n");
        text.Append($"    }}\n\n    pub enum {name}Data {{\n");
        var kinds = new StringBuilder();
        foreach (var kind in param.Kinds)
        {
            var data = generator.DataType(param, kind.Type);
            Doc(text, "        ", source.Summary(kind.Type));
            var defaultName = kind.Type.GetProperty("Name")?.GetValue(kind.New) as string ?? "";
            var entry = $"        {kind.Type.Name}({data?.Name ?? "NoData"}) = {kind.Number}, {Names.Quote(kind.List)},";
            text.Append(entry).Append(entry.Length + defaultName.Length + 4 > Width ? "\n            " : " ").Append($"{Names.Quote(defaultName)};\n");
            if (data == null || !_done.Add(data))
                continue;

            var steps = Generator.Flat(kind.Layout.Sections.SelectMany(s => s.Ops)).Select(op => op.Text).ToHashSet();
            // The reader leaves a struct null that it doesn't read, unless a hook has more to say
            bool IsNull(Field f) => f.Default == f.Type + "::default()" && !steps.Contains($"nested({Names.Snake(f.Member.Name)})") && !generator.Hooks.Any(h => h.Read.Contains(f.Member.Name));
            // One that the writer can do without
            bool CanBeNull(Field f) => generator.Hooks.Any(h => h.Write?.Contains($"if ({f.Member.Name} == null)") == true);
            var fields = Fields(kind.New, t => !t.IsAssignableFrom(param.Entry))
                .Select(f => IsNull(f) ? f with { Type = $"Option<{f.Type}>", Default = $"Some({f.Default})", IsNull = true } : f)
                .Select(f => !f.IsNull && CanBeNull(f) ? f with { Type = $"Option<{f.Type}>", Default = $"Some({f.Default})" } : f)
                .Select(f => kind.Layout.Extra.Contains(Names.Snake(f.Member.Name)) ? f with { Type = $"Option<{TrimOption(f.Type)}>", Default = "None", IsNull = false } : f).ToList();
            var own = new StringBuilder("\nstructs! {\n");
            Doc(own, "    ", source.Summary(data));
            own.Append($"    pub struct {data.Name} as {Names.Quote(FullName(data))} {{\n");
            WriteFields(own, fields);
            WriteIgnored(own, kind.Layout.Sections.SelectMany(s => s.Ops));
            WriteRest(own, kind);
            own.Append("    }\n}\n");
            var unread = Unread(kind.Type, fields.Where(f => !kind.Layout.Extra.Contains(Names.Snake(f.Member.Name))).ToList(), kind.New);
            if (unread.Count > 0 && kind.Layout.Sections.Count == 0)
                report.Add(kind.Type, $"has nowhere to put {string.Join(", ", unread.Select(op => op.Text))}");
            own.Append($"\nlayout! {{\n    {data.Name} in Section {{\n");
            foreach (var (section, ops) in kind.Layout.Sections)
            {
                // These come only if there is something in their field, and don't always get read
                var extra = kind.Layout.Extra.Contains(section);
                own.Append($"        {section}{(extra ? $" if {section}" : "")} {{\n");
                Ops(own, extra ? ops : [.. unread, .. ops], 3);
                if (!extra)
                    unread = [];
                own.Append("        }\n");
            }
            own.Append("    }\n}\n");
            // The structs it has come after it
            var nested = _structs.ToString();
            _structs.Clear();
            kinds.Append(own).Append(nested);
        }
        text.Append("    }\n}\n");

        var layoutText = new StringBuilder($"\nlayout! {{\n    {name} {{\n");
        Ops(layoutText, [.. Unread(param.Entry, common, param.Kinds[0].New), .. head], 2);
        layoutText.Append("    }\n}\n");

        var body = text.ToString() + layoutText + _structs + kinds;
        var result = new StringBuilder("//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.\n\n");
        if ((body.Contains("hook(") || body.Contains("hooks::")))
            result.Append("use super::hooks;\n");
        var macros = new List<string> { "entries", "layout", "sections" };
        if (_enums.Count > 0)
            macros.Add("enums");
        if (body.Contains("structs! {"))
            macros.Add("structs");
        var items = macros.Order(StringComparer.Ordinal).ToList();
        if (body.Contains("(NoData)"))
            items.Add("NoData");
        if (_imports.Contains("crate::Shape"))
            items.Add("Shape");
        result.Append($"use crate::{{{string.Join(", ", items)}}};\n");
        var io = _imports.Where(i => i.StartsWith("sb_io::")).Select(i => i[7..]).Order(StringComparer.Ordinal).ToList();
        if (io.Count > 0)
            result.Append(io.Count == 1 ? $"use sb_io::{io[0]};\n" : $"use sb_io::{{{string.Join(", ", io)}}};\n");
        result.Append($"\nsections! {{ {string.Join(", ", sections)} }}\n".Replace("{  }", "{}"));
        result.Append(body);
        foreach (var type in _enums)
            Enumeration(result, type);
        return result.ToString();
    }

    private void Enumeration(StringBuilder text, Type type)
    {
        var repr = Element(null, type.GetEnumUnderlyingType());
        text.Append("\nenums! {\n");
        Doc(text, "    ", source.Summary(type));
        text.Append($"    pub {type.Name}: {repr} as {Names.Quote(FullName(type))} {{\n");
        foreach (var name in type.GetFields(BindingFlags.Public | BindingFlags.Static).Select(f => f.Name))
        {
            var constant = Names.Snake(name).ToUpperInvariant();
            text.Append($"        {(char.IsDigit(constant[0]) ? "_" + constant : constant)} {Names.Quote(name)} = {Convert.ToInt64(Enum.Parse(type, name))},\n");
        }
        text.Append("    }\n}\n");
    }

    /// <summary>C#'s ToString.</summary>
    private string Label()
    {
        var method = source.Method(param.Entry, "ToString");
        var body = method == null ? "" : string.Join(" ", Source.Statements(method).Select(s => s.WithoutTriviaText()));
        var match = System.Text.RegularExpressions.Regex.Match(body, "^return \\$\"(.*)\";$");
        if (method == null)
            return "v.kind().type_name.to_string()";
        if (!match.Success)
        {
            var name = Names.Snake(param.Entry.Name);
            generator.Hooks.Add(new Hook(name + "_label", FullName(param.Entry), body, null));
            return $"hooks::{name}_label(v)";
        }
        var args = new List<string>();
        var format = System.Text.RegularExpressions.Regex.Replace(match.Groups[1].Value, "\\{([\\w.?]+)\\}", m =>
        {
            args.Add(m.Groups[1].Value switch
            {
                "Type" => "v.kind().name", "Shape.Type" => "v.shape.name()",
                var member when member.EndsWith(".Count") => $"v.{Names.Snake(member[..^6].TrimEnd('?'))}.len()", var member when Layout.Member(param.Entry, member) is { } name && Layout.TypeOf(name) == typeof(string) && IsReference(name) => $"v.{Names.Snake(member)}.as_deref().unwrap_or_default()",
                var member => "v." + Names.Snake(member),
            });
            return "{}";
        });
        return format == "{}" ? $"{args[0]}.to_string()" : $"format!(\"{format}\", {string.Join(", ", args)})";
    }

    // ---- Steps ----

    private void Ops(StringBuilder text, List<Op> ops, int depth)
    {
        var indent = new string(' ', depth * 4);
        var line = "";
        void Flush()
        {
            if (line != "")
                text.Append(indent).Append(line).Append('\n');
            line = "";
        }
        foreach (var item in Joined(ops, ops))
        {
            if (item.Body != null)
            {
                Flush();
                text.Append(Wrapped(item.Text, indent)).Append(" {\n");
                Ops(text, item.Body, depth + 1);
                text.Append($"{indent}}},\n");
                continue;
            }
            var step = item.Text + ",";
            if (line != "" && indent.Length + line.Length + step.Length + 1 > Width)
                Flush();
            line += line == "" ? step : " " + step;
            if (step.Length + indent.Length > Width)
            {
                text.Append(Wrapped(line, indent)).Append('\n');
                line = "";
            }
        }
        Flush();
    }

    /// <summary>A step that can be too long for one line.</summary>
    private static string Wrapped(string step, string indent)
    {
        var text = new StringBuilder(indent);
        var column = indent.Length;
        foreach (var word in step.Split(' '))
        {
            if (column + word.Length > Width - 2)
            {
                text.Append($"\n{indent}   ");
                column = indent.Length + 3;
            }
            text.Append(column == indent.Length ? word : " " + word);
            column += word.Length + 1;
        }
        return text.ToString();
    }

    /// <summary>Joins steps of the same sort, and puts in what the offsets depend on.</summary>
    private IEnumerable<Op> Joined(List<Op> ops, List<Op> all)
    {
        Op last = null;
        foreach (var original in ops.SelectMany(op => op.Parts ?? [op]))
        {
            var op = original;
            if (op.Is("offset"))
            {
                var at = all.FirstOrDefault(o => o.Text == "at" && o.Label == op.Label);
                // A reader that only skips what isn't there says nothing about whether it should be
                var skips = System.Text.RegularExpressions.Regex.Match(at?.ReadCondition ?? "", @"^(Has\w+ && )?\w+ != 0L?$");
                // A hook beside it may have its own check
                var skipped = op.Condition == null && skips.Success && !(skips.Groups[1].Success && all.Any(o => o.Is("hook")));
                var presence = at != null && Generator.CanMiss(param, at) ? Presence(at)
                    : at == null || (op.Condition == null && !skipped) ? "any" : Presence(at).TrimEnd('?').Replace("any", "");
                op = Op.Of(presence == "" ? $"offset({op.Label})" : $"offset({op.Label}: {presence})", "");
            }
            else if (op.Text == "at")
            {
                var presence = Presence(op);
                op = new Op { Text = presence == "" ? $"at({op.Label})" : $"at({op.Label}: {presence})", Body = op.Body };
            }
            else if (op.Text == "consts")
                op = Op.Of($"consts({op.Const.Value.Type}: {op.Const.Value.Value})", "");

            if (last != null && Join(last.Text, op) is { } joined)
            {
                last = Op.Of(joined, "");
                continue;
            }
            if (last != null)
                yield return last;
            last = op;
        }
        if (last != null)
            yield return last;
    }

    private static string Join(string last, Op op)
    {
        if (op.Body != null || last.StartsWith("consts(varint"))
            return null;
        foreach (var pattern in new[] { @"^(fields\()", @"^(consts\(\w+: )", @"^(cast\(\w+, )", @"^(refs\(\w+, [\w.]+, )", @"^(refs_in\(\w+, [\w.]+, )" })
        {
            var match = System.Text.RegularExpressions.Regex.Match(op.Text, pattern);
            if (match.Success && last.StartsWith(match.Value))
                return $"{last[..^1]}, {op.Text[match.Length..]}";
        }
        return null;
    }

    /// <summary>The section or shape an offset belongs to, with a question mark if it can still be missing.</summary>
    private string Presence(Op at)
    {
        // The reader also accepts 0
        var optional = System.Text.RegularExpressions.Regex.IsMatch(at.ReadCondition ?? "", @"^(\w+ && |Shape\.HasShapeData && )?\w+ != 0L?$") ? "?" : "";
        var section = at.Body.FirstOrDefault(op => op.Is("section"));
        if (Generator.CanMiss(param, at))
            return section.Text[8..^1] + " or missing";
        if (at.Condition == null)
            return optional == "" ? "" : "any?";
        if (at.Condition == "Shape.HasShapeData")
            return "shape" + optional;
        if (section != null)
            return section.Text[8..^1] + optional;
        report.Add(param.Entry, $"{at.Label} depends on something the layout can't say: {at.Condition}");
        return "";
    }
}
