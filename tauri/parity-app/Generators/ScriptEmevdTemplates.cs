using Microsoft.Extensions.Logging.Abstractions;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.EmevdEditor;
using System.Globalization;
using System.Reflection;
using System.Text;

namespace Smithbox.Parity.ScriptEmevdTemplatesFixtures;

/// <summary>
/// Templates that come with the program (each, or for games with many every second to fourth), filled in several ways, some of them wrong: the values of every copy, those that stay
/// when some aren't wanted, and the lines. Also a template made from some lines of the event that it was taken from.
/// tests/templates.rs compares all of it. Long texts are there as hashes; EMEVD_PLAIN=1 writes them whole, which isn't to be
/// committed.
/// </summary>
public sealed class ScriptEmevdTemplates : IFixtureGenerator
{
    public string Crate => "ed-emevd";

    private static readonly bool Plain = Environment.GetEnvironmentVariable("EMEVD_PLAIN") != null;

    private sealed record Case(string[] Fills, string Problem, string Copies, string Kept, string Lines);

    private sealed record Made(string Hazard, string Lines, string Template, string Outline);

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptEmevdTemplates).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets", "EMEVD"));
        StudioCore.Smithbox.SbLoggerFactory = NullLoggerFactory.Instance;

        foreach (var file in Directory.GetFiles(Path.Join(assets, "Templates"), "*.json").Order(StringComparer.Ordinal))
        {
            var game = Path.GetFileNameWithoutExtension(file);
            var catalog = EmevdCatalog.Load(Path.Join(assets, "Layouts", $"{game}.json"));
            var random = new Random(game.Sum(c => c));
            fixtures.Json($"emevd_templates/{game}.json", EmevdTemplates.LoadSet(file).Templates.Where((_, i) => i % Math.Max(1, new FileInfo(file).Length / 100000) == 0).Select(t => new
            {
                Made = MakeFrom(catalog, t, random),
                Cases = Enumerable.Range(0, 3).Select(_ => Run(t, random)).ToArray(),
            }).ToArray());
        }
    }

    private static Made MakeFrom(EmevdCatalog catalog, EmevdTemplate t, Random random)
    {
        var ev = EmevdTemplates.MakeEvent(t, 1000, (IReadOnlyList<double>)null, out _);
        var script = EmevdScript.Build(catalog, ev);
        var lines = Enumerable.Range(0, script.Lines.Count).Where(_ => random.Next(4) > 0).ToList();
        if (random.Next(3) == 0 || lines.Count == 0)
            lines = Enumerable.Range(0, script.Lines.Count).ToList();
        return new Made(EmevdTemplateFill.RepeatHazard(catalog, t).ToString(), string.Join(",", lines),
            Short(EmevdTemplates.Write(EmevdTemplates.FromLines(catalog, script, lines, "made"))), EmevdTemplates.Outline(script));
    }

    private static Case Run(EmevdTemplate t, Random random)
    {
        var count = random.Next(1, 9);
        var fills = t.Fields.Select(f => Fill(f, count, random)).ToList();
        var texts = fills.Select(Text).ToArray();
        var copies = EmevdTemplateFill.Expand(t, fills, out var problem);
        if (copies == null)
            return new Case(texts, problem, null, null, null);
        var kept = t.Fields.Count == 0 ? copies : EmevdTemplateFill.Filter(t, fills, copies, 0, v => (long)v % 3 != 0);
        var lines = EmevdTemplateFill.BuildAll(t, copies, out problem);
        return new Case(texts, problem, Short(Values(copies)), Short(Values(kept)), lines == null ? null : Short(string.Join(" ", lines.Select(Text))));
    }

    private static EmevdFieldFill Fill(EmevdTemplateField field, int count, Random random)
    {
        var fill = EmevdFieldFill.Of(field);
        fill.Mode = random.Next(6) switch { 0 => EmevdFillMode.Range, 1 => EmevdFillMode.List, 2 => EmevdFillMode.Counter, _ => EmevdFillMode.Value };
        string Number(double value) => EmevdTemplateFill.Format(field, value);
        // Now and then another count, or something that is no number
        if (random.Next(40) == 0)
            count++;
        string Odd(string text) => random.Next(200) switch
        {
            0 => "", 1 => "x1", 2 => "1.5", 3 => "0x1F", 4 => "-1", 5 => "+7", 6 => "99999999999", 7 => " 12 ", 8 => "0xFFFFFFFFFFFFFFFF", 9 => "1e2", 10 => "300", 11 => ".25",
            _ => text,
        };
        var step = random.Next(4) switch { 0 => 10, 1 => -1, _ => 1 } * (field.IsFloat && random.Next(2) == 0 ? 0.1 : 1);
        fill.Value = Odd(fill.Value);
        fill.From = Odd(fill.From);
        fill.Step = random.Next(100) == 0 ? "0" : Odd(Number(step));
        fill.To = random.Next(100) == 0 ? Number(field.Default + 100000) : Odd(Number(field.Default + (count - 1) * step));
        var separator = random.Next(3) switch { 0 => ", ", 1 => ";", _ => " \n" };
        fill.List = random.Next(40) == 0 ? " , " : string.Join(separator, Enumerable.Range(0, count).Select(i => Odd(Number(field.Default + i * 2)) is { Length: > 0 } text ? text : "8"));
        return fill;
    }

    private static string Values(List<List<double>> copies) => string.Join(" ", copies.Select(c => string.Join(",", c)));

    /// <summary>Only what counts.</summary>
    private static string Text(EmevdFieldFill f) => f.Mode switch
    {
        EmevdFillMode.Range => $"Range|{f.From}|{f.To}|{f.Step}",
        EmevdFillMode.List => $"List|{f.List}",
        EmevdFillMode.Counter => $"Counter|{f.From}|{f.Step}",
        _ => $"Value|{f.Value}",
    };

    private static string Text(EmevdClipLine l) =>
        $"{l.Bank}.{l.ID}{(l.Args.Length > 0 ? $":{Convert.ToHexString(l.Args)}" : "")}{(l.Layer == null ? "" : $"/{l.Layer}")}"
        + string.Concat(l.Params.Select(p => $"<{p.Target},{p.Source},{p.Size},{p.UnkID}"));

    private static string Short(string text) => Plain || text.Length <= 72 ? text : $"#{Encoding.UTF8.GetBytes(text).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL):x16}";
}
