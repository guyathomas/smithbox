using Microsoft.Extensions.Logging.Abstractions;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.EmevdEditor;
using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;

namespace Smithbox.Parity.ScriptEmevdCodeFixtures;

/// <summary>
/// The made-up event files of ScriptEmevdCore as scripts, and scripts read back: as they were written, and with lines changed at
/// random, which mostly makes them wrong. tests/code.rs compares all of it. Long texts are there as hashes. For a longer look for
/// differences: EMEVD_EDITS=[edits per file], EMEVD_SEED=[number], and EMEVD_PLAIN=1 for texts without hashes. Don't commit what that
/// writes. ScriptEmevdCore has to be written before.
/// </summary>
public sealed class ScriptEmevdCode : IFixtureGenerator
{
    public string Crate => "ed-emevd";

    private static readonly bool Plain = Environment.GetEnvironmentVariable("EMEVD_PLAIN") != null;
    private static readonly int Seed = int.Parse(Environment.GetEnvironmentVariable("EMEVD_SEED") ?? "1");
    private static readonly int Edits = int.Parse(Environment.GetEnvironmentVariable("EMEVD_EDITS") ?? "24");

    private const string Asked = "\u0001";

    private sealed record Case(string[] Edits, string Read);

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptEmevdCode).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var layouts = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets", "EMEVD", "Layouts"));
        var made = Path.GetFullPath(Path.Join(root, "..", "crates", "ed-emevd", "tests", "fixtures", "emevd_core"));
        StudioCore.Smithbox.SbLoggerFactory = NullLoggerFactory.Instance;

        foreach (var path in Directory.GetFiles(layouts, "*.json").Order(StringComparer.Ordinal))
        {
            var game = Path.GetFileNameWithoutExtension(path);
            var catalog = EmevdCatalog.Load(path);
            var random = new Random(Seed * 1000 + game.Sum(c => c));
            using var files = JsonDocument.Parse(File.ReadAllText(Path.Join(made, $"{game}.json")));
            fixtures.Json($"emevd_code/{game}.json", new
            {
                Names = Names(catalog),
                Files = files.RootElement.EnumerateArray().Select(f => Run(catalog, f, random)).ToArray(),
            });
        }
    }

    private static string Names(EmevdCatalog catalog)
    {
        var names = EmevdCodeNames.For(catalog);
        var defs = catalog.Classes.Values.SelectMany(c => c.Instructions.Values).Select(d => $"{d.Bank}.{d.ID}={names.Name(d.Bank, d.ID)}");
        var values = names.EnumValues.Select(v => $"{v.Enum}.{names.EnumValue(v.Enum, v.Name)}={v.Name}");
        return Short(string.Join(" ", defs.Concat(values).Order(StringComparer.Ordinal)));
    }

    private static object Run(EmevdCatalog catalog, JsonElement file, Random random)
    {
        var emevd = new EMEVD();
        emevd.Events.AddRange(file.GetProperty("Events").EnumerateArray().Select(e => EventOf(e.GetProperty("In").GetString())));
        var comments = new Dictionary<object, string>(ReferenceEqualityComparer.Instance);
        string[] said = ["A comment", "Two\nlines", " with # and \"quotes\"", "one\n\n  three", "é"];
        var places = new List<string>();
        for (var e = 0; e < emevd.Events.Count; e++)
        {
            for (var l = -1; l < emevd.Events[e].Instructions.Count; l++)
            {
                if (random.Next(12) > 0)
                    continue;
                var text = random.Next(said.Length);
                comments[l < 0 ? emevd.Events[e] : emevd.Events[e].Instructions[l]] = said[text];
                places.Add($"{e},{l},{text}");
            }
        }

        var code = EmevdCode.Write(emevd, catalog, b => comments.GetValueOrDefault(b), e => e.ID % 3 == 0 ? $"Name\n{e.ID}" : null);
        var index = emevd.Events.Select((e, i) => (e, i)).ToDictionary(p => p.e, p => p.i, ReferenceEqualityComparer.Instance);
        var lines = code.Text.Split('\n').ToList();
        return new
        {
            Comments = string.Join(" ", places),
            Text = Short(code.Text),
            Blocks = Short(string.Join(" ", code.LineBlocks.OrderBy(b => b.Key).Select(b => $"{b.Key}:{index[b.Value.Event]}.{b.Value.Index}"))),
            Read = Read(code.Text, emevd, catalog),
            Lines = Short(string.Join("\n", lines.Select(l => Line(l, catalog)))),
            Edits = Enumerable.Range(0, Edits).Select(i => Edit(lines, emevd, catalog, random)).ToArray(),
        };
    }

    private static Case Edit(List<string> written, EMEVD emevd, EmevdCatalog catalog, Random random)
    {
        var lines = written.ToList();
        var edits = new List<string>();
        for (var count = random.Next(4) == 0 ? 3 : 1; count > 0; count--)
        {
            var at = random.Next(lines.Count);
            var (removed, added) = Change(lines, at, random);
            edits.Add($"{at}|{removed}|{added.Count}|{string.Join("\n", added)}");
            lines.RemoveRange(at, removed);
            lines.InsertRange(at, added);
        }
        return new Case(edits.ToArray(), Read(string.Join("\n", lines), emevd, catalog));
    }

    private static (int Removed, List<string> Added) Change(List<string> lines, int at, Random random)
    {
        var line = lines[at];
        var text = line.TrimStart();
        var indent = line[..^text.Length];
        string[] own = ["pass", "else:", "default:", "case:", "switch:", "event 5 restart:", "event 1000 end:", "event 1000 Unknown3:", "event x default:", "event 7 never:", "event 7:", "# said",
            "raw(1000, 3, \"01000000\")", "raw(1000, 3, \"0100 0000\", X0_4@0)", "raw(2003, 66, \"0\")", "raw(1, 2)", "raw(x, 2, \"\")", "raw(1, 2, 3)", "raw(1, 2, \"\", X0@1)", "i1000_3(2)", "i1000_3(break)",
            "i1000_3(break 2)", "i1000_3(break 9)", "i1000_3(break 0)", "i1000_3(300)", "i1000_3(0x2, 1)", "i1000_3():", "i1000_103(1)", "i1000_103(1):", "else i1000_103(1):", "else i1000_3():", "i1014_1()", "i1014_1():", "i99_99()",
            "Nothing(1)", "i1001_0(1.5f)", "i1001_0(.5)", "i1001_0(1e2) layer 4", "i1001_0(X0_4=2.5)", "i1001_0(-)", "i1001_1(0x10)", "i1001_1(1.5)", "i1001_1(-0x1)", "i1001_1(5) layer", "i1001_1(5) layer x", "i1001_1(5", "é(1)", "(1)", "i1001_1(,)"];
        switch (random.Next(12))
        {
            case 0:
                return (1, []);
            case 1:
                return (1, [line, line]);
            case 2:
                return (1, [(random.Next(4) switch { 0 => "    ", 1 => " ", 2 => "\t", _ => "        " }) + line]);
            case 3:
                return (1, [line.Length > 4 ? line[random.Next(1, 5)..] : ""]);
            case 4:
                return (1, [line.EndsWith(':') ? line[..^1] : line + ":"]);
            case 5:
            {
                // A block moves out, or its lines lose it
                var count = Math.Min(random.Next(1, 6), lines.Count - at);
                return (count, lines.Skip(at).Take(count).Reverse().ToList());
            }
            case 6 or 7:
            {
                // Another number or word
                var starts = Enumerable.Range(0, line.Length).Where(i => char.IsAsciiLetterOrDigit(line[i]) && (i == 0 || !char.IsAsciiLetterOrDigit(line[i - 1]))).ToList();
                if (starts.Count == 0)
                    return (1, [line]);
                var start = starts[random.Next(starts.Count)];
                var end = start;
                while (end < line.Length && char.IsAsciiLetterOrDigit(line[end]))
                    end++;
                string[] words = ["0", "1", "2", "-1", "7", "255", "256", "70000", "0xFF", "1.5", "X0_4", "X4_1=3", "X8_2=", "On", "break", "break 2", "Main", "é", "", "99999999999999999999", "restart", "5000000000"];
                return (1, [line[..start] + words[random.Next(words.Length)] + line[end..]]);
            }
            case 8:
            {
                string[] parts = ["(", ")", "#", "\"", ":", ",", "=", "@", " ", "é", "\U0001D4B3", "0", "\r"];
                var place = random.Next(line.Length + 1);
                return (1, [line[..place] + parts[random.Next(parts.Length)] + line[place..]]);
            }
            case 9:
                return (1, line.Length > 0 ? [line.Remove(random.Next(line.Length), 1)] : [line]);
            default:
                return (0, [(indent.Length == 0 && random.Next(3) > 0 ? "    " : indent) + own[random.Next(own.Length)]]);
        }
    }

    private static string Problem(EmevdCodeError e) => $"{e.Line}:{e.Column} {e.Key["EMEVD_Code_".Length..]} {string.Join("|", e.Args)}".TrimEnd();

    private static string Read(string text, EMEVD emevd, EmevdCatalog catalog)
    {
        var read = EmevdCode.Read(text, emevd, catalog, _ => Asked);
        if (read.Error != null)
            return Problem(read.Error);
        var changes = read.Changes.ToDictionary(c => c.New.Event, c => c.New, ReferenceEqualityComparer.Instance);
        var events = read.Events.Select(e =>
        {
            var old = emevd.Events.FindIndex(o => ReferenceEquals(o, e));
            if (old < 0)
                return $"+{Of(e.ID, e.RestBehavior, e.Instructions, e.Parameters)}";
            return changes.TryGetValue(e, out var now) ? $"{old}~{Of(now.Id, now.Rest, now.Instructions, now.Parameters)}" : $"{old}";
        });
        var said = read.Comments.Select((c, i) => (c.Text, i)).Where(c => c.Text.Length > 0).Select(c => $"{c.i}={c.Text}");
        return string.Join(" / ", new[] { $"{read.Rebuilt},{read.Added},{read.Removed},{(read.OrderChanged ? 1 : 0)}", Short(string.Join(" ", events)), Short(string.Join(" ", said)), Short(string.Join(" ", read.Warnings.Select(Problem))) });
    }

    private static string Line(string text, EmevdCatalog catalog)
    {
        var line = EmevdCode.ReadLine(text, catalog, out var spans);
        return line == null ? "-" : $"{Of(line.Instr)}|{string.Join(" ", line.Params.Values.Select(Of))}|{string.Join(" ", spans.Select(s => $"{s.Start}-{s.End}:{s.Offset}"))}";
    }

    private static string Of(long id, EMEVD.Event.RestBehaviorType rest, List<EMEVD.Instruction> lines, List<EMEVD.Parameter> parameters) =>
        $"{id}{((int)rest == 0 ? "" : $";{(int)rest}")}|{string.Join(" ", lines.Select(Of))}|{string.Join(" ", parameters.Select(Of))}";

    private static string Of(EMEVD.Instruction i) => $"{i.Bank}.{i.ID}{(i.ArgData.Length > 0 ? $":{Convert.ToHexString(i.ArgData)}" : "")}{(i.Layer == null ? "" : $"/{i.Layer}")}";

    private static string Of(EMEVD.Parameter p) => $"{p.InstructionIndex},{p.TargetStartByte},{p.SourceStartByte},{p.ByteCount},{p.UnkID}";

    /// <summary>As ScriptEmevdCore writes it: [ID];[rest];[name];[offset]|[lines]|[parameters]</summary>
    private static EMEVD.Event EventOf(string text)
    {
        var parts = text.Split('|');
        var head = parts[0].Split(';');
        var ev = new EMEVD.Event(long.Parse(head[0]), head.Length > 1 ? (EMEVD.Event.RestBehaviorType)int.Parse(head[1]) : 0);
        foreach (var line in parts[1].Split(' ', StringSplitOptions.RemoveEmptyEntries))
        {
            var layer = line.Split('/');
            var args = layer[0].Split(':');
            var key = args[0].Split('.');
            ev.Instructions.Add(new EMEVD.Instruction(int.Parse(key[0]), int.Parse(key[1]), args.Length > 1 ? Convert.FromHexString(args[1]) : []) { Layer = layer.Length > 1 ? uint.Parse(layer[1]) : null });
        }
        foreach (var param in parts[2].Split(' ', StringSplitOptions.RemoveEmptyEntries))
        {
            var n = param.Split(',').Select(long.Parse).ToArray();
            ev.Parameters.Add(new EMEVD.Parameter(n[0], n[1], n[2], (int)n[3]) { UnkID = (int)n[4] });
        }
        return ev;
    }

    private static string Short(string text) => Plain || text.Length <= 72 ? text : $"#{Encoding.UTF8.GetBytes(text).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL):x16}";
}
