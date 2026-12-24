using SoulsFormats;
using StudioCore.Editors.EsdEditor;
using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;

namespace Smithbox.Parity.ScriptEsdCodeFixtures;

/// <summary>
/// The files of EsdCoreStructure as scripts, and scripts read back: as they were written, and with lines changed at random, which mostly
/// makes them wrong. tests/code.rs compares all of it. Long texts are there as hashes. For a longer look for differences:
/// ESD_EDITS=[edits per file], ESD_SEED=[number], and ESD_PLAIN=1 for texts without hashes. Don't commit what that writes.
/// EsdCoreStructure has to be written before.
/// </summary>
public sealed class ScriptEsdCode : IFixtureGenerator
{
    public string Crate => "ed-esd";

    private static readonly bool Plain = Environment.GetEnvironmentVariable("ESD_PLAIN") != null;
    private static readonly int Seed = int.Parse(Environment.GetEnvironmentVariable("ESD_SEED") ?? "1");
    private static readonly int Edits = int.Parse(Environment.GetEnvironmentVariable("ESD_EDITS") ?? "40");

    private const string Asked = "\u0001";

    private sealed record Case(string[] Edits, string Read);

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptEsdCode).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var catalogues = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets", "ESD", "Catalogues"));
        var made = Path.GetFullPath(Path.Join(root, "..", "crates", "ed-esd", "tests", "fixtures", "esd_core", "structure", "views.json"));
        // One without a catalogue
        string[] games = [.. Directory.GetFiles(catalogues, "*.json").Select(Path.GetFileNameWithoutExtension).Order(StringComparer.Ordinal), ""];
        var catalogs = games.Select(game => game == "" ? null : EsdCatalog.Load(Path.Join(catalogues, $"{game}.json")).For(EsdScriptKind.Talk)).ToArray();

        fixtures.Json("esd_code/names.json", games.Zip(catalogs).Where(g => g.Second != null).Select(g => new { Game = g.First, Names = Names(g.Second) }));
        using var files = JsonDocument.Parse(File.ReadAllText(made));
        var random = new Random(Seed);
        fixtures.Json("esd_code/files.json", files.RootElement.EnumerateArray().Select((f, i) => (f, i)).Where(f => !IsCircular(f.f.GetProperty("esd")))
            .Select(f => Run(f.i, f.f.GetProperty("esd"), games[f.i % games.Length], catalogs[f.i % games.Length], random)).ToArray());
    }

    private static string Names(EsdKindCatalog catalog)
    {
        var names = catalog.Commands.Keys.Select(k => $"{k.Item1}.{k.Item2}={EsdScript.CommandName(catalog, k.Item1, k.Item2)}");
        var old = catalog.Commands.Values.SelectMany(d => d.OldNames).Distinct().Select(n => $"{n}={(EsdScript.CommandKey(catalog, n) is { } k ? $"{k.Bank}.{k.Id}" : "")}");
        return Short(string.Join(" ", names.Concat(old).Order(StringComparer.Ordinal)));
    }

    #region Files

    private static bool IsCircular(JsonElement file)
    {
        var next = file.GetProperty("conditions").EnumerateArray().Select(c => c[3].EnumerateArray().Select(n => n.GetInt32()).ToArray()).ToArray();
        bool IsIn(int one, List<int> around) => around.Contains(one) || next[one].Any(n => IsIn(n, [.. around, one]));
        return Enumerable.Range(0, next.Length).Any(i => IsIn(i, []));
    }

    /// <summary>As the dumps of EsdCoreStructure are. The conditions are also given by their numbers</summary>
    private static (ESD, List<ESD.Condition>) FileOf(JsonElement file)
    {
        List<ESD.CommandCall> Commands(JsonElement list) => list.EnumerateArray().Select(c =>
        {
            var parts = c.GetString().Split(' ');
            var key = parts[0].Split(':');
            return new ESD.CommandCall(int.Parse(key[0]), int.Parse(key[1]), parts.Skip(1).Select(System.Convert.FromHexString).ToArray());
        }).ToList();
        var given = file.GetProperty("conditions").EnumerateArray().ToList();
        var conditions = given.Select(c => new ESD.Condition { TargetState = c[0].ValueKind == JsonValueKind.Null ? null : c[0].GetInt64(), Evaluator = System.Convert.FromHexString(c[1].GetString()), PassCommands = Commands(c[2]) }).ToList();
        List<ESD.Condition> Conditions(JsonElement list) => list.EnumerateArray().Select(n => conditions[n.GetInt32()]).ToList();
        for (var i = 0; i < given.Count; i++)
            conditions[i].Subconditions = Conditions(given[i][3]);
        var esd = new ESD(true, 3);
        foreach (var machine in file.GetProperty("machines").EnumerateArray())
            esd.StateGroups.Add(machine[0].GetInt64(), machine[1].EnumerateArray().ToDictionary(s => s[0].GetInt64(), s => new ESD.State
            {
                EntryCommands = Commands(s[1]), WhileCommands = Commands(s[2]), ExitCommands = Commands(s[3]), Conditions = Conditions(s[4])
            }));
        return (esd, conditions);
    }

    #endregion

    private static object Run(int index, JsonElement file, string game, EsdKindCatalog catalog, Random random)
    {
        var (esd, conditions) = FileOf(file);
        var comments = new Dictionary<object, string>(ReferenceEqualityComparer.Instance);
        string[] said = ["A comment", "Two\nlines", " with # and \"quotes\"", "one\n\n  three", "é"];
        var places = new List<string>();
        void Maybe(object block, string place)
        {
            if (random.Next(8) > 0)
                return;
            var text = random.Next(said.Length);
            comments[block] = said[text];
            places.Add($"{place},{text}");
        }
        void List(List<ESD.CommandCall> list, string place)
        {
            for (var i = 0; i < list.Count; i++)
                Maybe(list[i], $"{place},{i}");
        }
        foreach (var (id, machine) in esd.StateGroups)
        {
            foreach (var (state, s) in machine)
            {
                Maybe(s, $"State,{id},{state}");
                List(s.EntryCommands, $"Entry,{id},{state}");
                List(s.WhileCommands, $"During,{id},{state}");
                List(s.ExitCommands, $"Exit,{id},{state}");
            }
        }
        for (var i = 0; i < conditions.Count; i++)
        {
            Maybe(conditions[i], $"Condition,{i}");
            List(conditions[i].PassCommands, $"Pass,{i}");
        }

        var code = EsdScript.Write(esd, catalog, b => comments.GetValueOrDefault(b), id => id % 3 == 0 ? $"Name\n{id}" : null);
        var lines = code.Text.Split('\n').ToList();
        return new
        {
            Index = index,
            Game = game,
            Comments = string.Join(" ", places),
            Text = Short(code.Text),
            Lines = Short(string.Join(" ", code.MachineLines.Select(m => $"{m.Value}:{m.Key}").Concat(code.StateLines.OrderBy(s => s.Value).Select(s => $"{s.Value}:{s.Key.Machine}.{s.Key.State}")))),
            Read = Read(code.Text, esd, catalog),
            Edits = Enumerable.Range(0, Edits).Select(i => Edit(lines, esd, catalog, random)).ToArray(),
        };
    }

    private static Case Edit(List<string> written, ESD esd, EsdKindCatalog catalog, Random random)
    {
        var lines = written.ToList();
        var edits = new List<string>();
        for (var count = random.Next(4) == 0 ? 3 : 1; count > 0 && lines.Count > 0; count--)
        {
            var at = random.Next(lines.Count);
            var (removed, added) = Change(lines, at, random);
            edits.Add($"{at}|{removed}|{added.Count}|{string.Join("\n", added)}");
            lines.RemoveRange(at, removed);
            lines.InsertRange(at, added);
        }
        return new Case(edits.ToArray(), Read(string.Join("\n", lines), esd, catalog));
    }

    private static (int Removed, List<string> Added) Change(List<string> lines, int at, Random random)
    {
        var line = lines[at];
        var text = line.TrimStart();
        var indent = line[..^text.Length];
        string[] own = ["pass", "stop", "stop", "else:", "always:", "always: goto 0", "always: pass", "else: goto 1", "elif arg0 == 1: goto 2", "elif 1", "if :", "if arg0 > 2: pass", "if 1: goto x", "if 1: return",
            "else 1: goto 0", "if f15(\"a:b\", 2): goto 0", "if call.Done(): goto 0", "goto 0", "goto 1", "goto 99", "goto -1", "goto", "goto 99999999999999999999", "state:", "state:", "state 7:", "state 1 :", "state -3:",
            "state x:", "state 1", "state 99999999999999999999:", "while:", "exit:", "while :", "return", "return 1", "return arg0 + 2", "return )", "return(1)", "# said", "#", "x0()", "x1(1, 2)", "x99999()", "m1()", "m1000 ( 1 )",
            "m_n4()", "m77()", "c1_19(1)", "c1_n5()", "c1_99999999999()", "c6_5()", "c7_n1(1)", "raw(\"41A1\")", "c1_19(raw(\"41a1\"), raw(\"\"))", "c1_19(call.Done())", "c1_19(1,)", "c1_19(,)", "c1_19((1)", "c1_19(1) 2", "c1_19(1))",
            "Nothing(1)", "é(1)", "1(1)", "if(1)", "stop()", "c1_19(1.5f, 0x10, -2)", "c1_19(\"a, b\")", "c1_19(\"𝒳\", (1)", "def x3():", "def m9(arg0):", "GetTalkListEntryResult()", "ShowShopMessage(1)"];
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
                string[] words = ["0", "1", "2", "-1", "7", "255", "256", "70000", "0xFF", "1.5", "arg0", "arg70", "if", "elif", "else", "always", "goto", "state", "é", "", "99999999999999999999", "x0", "x1", "m1", "5000000000"];
                return (1, [line[..start] + words[random.Next(words.Length)] + line[end..]]);
            }
            case 8:
            {
                string[] parts = ["(", ")", "#", "\"", ":", ",", "=", "[", " ", "é", "\U0001D4B3", "0", "\r", "\\"];
                var place = random.Next(line.Length + 1);
                return (1, [line[..place] + parts[random.Next(parts.Length)] + line[place..]]);
            }
            case 9:
                return (1, line.Length > 0 ? [line.Remove(random.Next(line.Length), 1)] : [line]);
            default:
                return (0, [(indent.Length == 0 && random.Next(3) > 0 ? "    " : indent) + own[random.Next(own.Length)]]);
        }
    }

    private static string Problem(EsdScriptError e) => $"{e.Line}:{e.Column} {e.Key} {string.Join("|", e.Args)}".TrimEnd();

    private static string Read(string text, ESD esd, EsdKindCatalog catalog)
    {
        EsdScriptResult read;
        try
        {
            read = EsdScript.Read(text, esd, catalog, _ => Asked);
        }
        catch (FormatException)
        {
            return "raw";
        }
        if (read.Error != null)
            return Problem(read.Error);
        var machines = read.Machines.Select(m => $"{m.Key}{(esd.StateGroups.TryGetValue(m.Key, out var old) ? ReferenceEquals(old, m.Value) ? "" : $"~{Of(m.Value)}" : $"+{Of(m.Value)}")}");
        var said = read.Comments.Select((c, i) => (c.Text, i)).Where(c => c.Text != null).Select(c => $"{c.i}={c.Text}");
        return string.Join(" / ", new[] { $"{read.Rebuilt},{read.Added},{read.Removed}", Short(string.Join(" ", machines)), Short(string.Join(" ", said)), Short(string.Join(" ", read.Warnings.Select(Problem))) });
    }

    private static string Of(Dictionary<long, ESD.State> machine) =>
        string.Concat(machine.Select(s => $"{{{s.Key} {Of(s.Value.EntryCommands)}|{Of(s.Value.WhileCommands)}|{Of(s.Value.ExitCommands)}|{Of(s.Value.Conditions)}}}"));

    private static string Of(List<ESD.CommandCall> commands) =>
        string.Join(";", commands.Select(c => $"{c.CommandBank}:{c.CommandID}{string.Concat(c.Arguments.Select(a => $",{System.Convert.ToHexString(a)}"))}"));

    private static string Of(List<ESD.Condition> conditions) =>
        string.Concat(conditions.Select(c => $"({c.TargetState} {System.Convert.ToHexString(c.Evaluator)} {Of(c.PassCommands)}{Of(c.Subconditions)})"));

    private static string Short(string text) => Plain || text.Length <= 72 ? text : $"#{Encoding.UTF8.GetBytes(text).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL):x16}";
}
