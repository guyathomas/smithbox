using Andre.IO.VFS;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.GparamEditor;
using StudioCore.Interface;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text.RegularExpressions;

namespace Smithbox.Parity.ScriptGparamSearchMasseditFixtures;

/// <summary>
/// What searches of the GPARAM Editor find in small files, and what Mass Edit plans for what it finds. The files are made
/// up, with keys that the annotations of Armored Core VI know, which have enums.
/// </summary>
public sealed class ScriptGparamSearchMassedit : IFixtureGenerator
{
    public string Crate => "ed-gparam";

    private static readonly string[] Types = ["Sbyte", "Short", "Int", "Long", "Byte", "Ushort", "Uint", "Ulong", "Float", "Double", "Bool", "Vector2", "Vector3", "Vector4", "Color"];
    private static readonly float[] Floats = [0, 1, -1, 0.5f, 2.25f, -3.75f, 100, 0.1f];
    private static readonly float[] Times = [0, 6, 12.5f, 18];

    private readonly Random Random = new(20261224);

    private T Pick<T>(IReadOnlyList<T> from) => from[Random.Next(from.Count)];
    private bool Chance(int of) => Random.Next(of) == 0;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptGparamSearchMassedit).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = assets;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(assets, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        CFG.Current.GparamEditor.GparamEditor_Annotation_Language = "English";
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = ProjectType.AC6, ProjectPath = "", DataPath = "" } };
        project.Handler = new ProjectEditorHandler(project);
        var data = project.Handler.GparamData = new GparamData(project);
        data.PrimaryBank = new GparamBank("Primary", project, EmptyVirtualFileSystem.Instance);
        data.SetupGparamAnnotations().Wait();
        data.SetupGparamEnums().Wait();

        var notes = data.Annotations.Entries.First(e => e.Key.Name == "English").Value.Params;
        var files = new[] { "test_a", "test_b" }.Select(name => (Name: name, File: NewFile(notes))).ToList();
        var sources = files.Select(file => new GparamQuerySource(new FileDictionaryEntry { Filename = file.Name, Extension = "gparam" }, "", file.File)).ToList();
        var runner = new GparamQueryRunner(null, project);
        var matcher = new GparamQueryMatcher(project);

        fixtures.Json("search_massedit/cases.json", new
        {
            Files = files.Select(file => new { file.Name, Data = Convert.ToBase64String(file.File.Write()) }).ToArray(),
            Searches = Enumerable.Range(0, 250).Select(_ => Search(runner, matcher, sources)).ToArray(),
            Edits = Enumerable.Range(0, 250).Select(_ => Edit(project, runner, matcher, sources)).ToArray()
        });
    }

    // ---- Files

    private GPARAM NewFile(List<GparamAnnotationEntry> notes)
    {
        var file = new GPARAM { Version = GPARAM.GparamVersion.V5, WideStrings = true, Data30 = [1, 2, 3, 4], Unk50 = 2, Params = [], UnkParamExtras = [] };
        var withEnum = notes.Where(note => note.Fields.Any(field => !string.IsNullOrEmpty(field.Enum))).ToList();
        foreach (var note in withEnum.Take(2).Append(Pick(notes)).Where(note => file.Params.All(group => group.Key != note.ID)))
        {
            var group = new GPARAM.Param { Key = note.ID, Name = $"{note.ID} name" };
            var known = note.Fields.Where(field => !string.IsNullOrEmpty(field.Enum)).Take(2).Concat(note.Fields.Where(field => string.IsNullOrEmpty(field.Enum)).Take(2));
            foreach (var field in known)
                group.Fields.Add(NewField(field.ID, field.Type[..^"Field".Length], field.Enum));
            file.Params.Add(group);
        }
        var others = new GPARAM.Param { Key = "Other things", Name = "others" };
        foreach (var type in Types.OrderBy(_ => Random.Next()).Take(9))
            others.Fields.Add(NewField($"{type} thing", type, null));
        file.Params.Add(others);
        return file;
    }

    private GPARAM.IField NewField(string key, string type, string isEnum)
    {
        var field = (GPARAM.IField)Activator.CreateInstance(typeof(GPARAM).GetNestedType($"{type}Field"));
        dynamic made = field;
        made.Key = key;
        made.Name = $"{key} name";
        for (var i = Random.Next(1, 6); i >= 0; i--)
        {
            var row = field.CreateDefaultValue(Random.Next(6) * (Chance(8) ? 100 : 1));
            row.TimeOfDay = Pick(Times);
            row.Value = NewValue(type, !string.IsNullOrEmpty(isEnum));
            if (!GparamUtils.IsSlotTaken(field, row.ID, row.TimeOfDay))
                field.InsertValueAt(field.Values.Count, row);
        }
        return field;
    }

    private object NewValue(string type, bool isEnum)
    {
        float Float() => Pick(Floats);
        return type switch
        {
            "Sbyte" => (sbyte)Random.Next(-128, 128),
            "Short" => (short)Random.Next(-32768, 32768),
            "Int" => isEnum ? Random.Next(5) : Chance(4) ? int.MaxValue - 1 : Random.Next(-5, 6),
            "Long" => Chance(2) ? Random.Next(5) : Random.NextInt64(long.MinValue, long.MaxValue),
            "Byte" => (byte)(Chance(2) ? Random.Next(3) : Random.Next(256)),
            "Ushort" => (ushort)Random.Next(65536),
            "Uint" => (uint)Random.Next(),
            "Ulong" => (ulong)Random.NextInt64(),
            "Float" => Float(),
            "Double" => (double)Float() / 3,
            "Bool" => Chance(2),
            "Vector2" => new Vector2(Float(), Float()),
            "Vector3" => new Vector3(Float(), Float(), Float()),
            "Vector4" => new Vector4(Float(), Float(), Float(), Float()),
            "Color" => Color.FromArgb(Random.Next(256), Random.Next(256), Random.Next(256), Random.Next(256)),
            _ => throw new NotSupportedException(type)
        };
    }

    // ---- Inputs

    /// <summary>A part of a text, or all of it, in any case.</summary>
    private string Part(string text)
    {
        if (text.Length > 1 && !Chance(3))
        {
            var start = Random.Next(text.Length - 1);
            text = text.Substring(start, Random.Next(1, Math.Min(12, text.Length - start) + 1));
        }
        return Random.Next(4) switch { 0 => text.ToUpperInvariant(), 1 => $" {text} ", _ => text };
    }

    private string GroupInput(GparamQueryMatcher matcher, GPARAM file)
    {
        var group = Pick(file.Params);
        return Part(Pick(new[] { group.Key, group.Name, matcher.GetGroupName(group.Key) }));
    }

    private string FieldInput(GparamQueryMatcher matcher, GPARAM file)
    {
        var group = Pick(file.Params);
        var field = Pick(group.Fields);
        return Part(Pick(new[] { field.Key, field.Name, matcher.GetFieldName(group.Key, field.Key) }));
    }

    private string ValueInput(GparamQueryMatcher matcher, GPARAM file, GparamQueryValueTarget target)
    {
        var group = Pick(file.Params);
        var field = Pick(group.Fields);
        var row = Pick(field.Values);
        var text = GparamQueryMatcher.FormatValue(target switch
        {
            GparamQueryValueTarget.ID => row.ID,
            GparamQueryValueTarget.TimeOfDay => row.TimeOfDay,
            _ => row.Value
        });
        var options = matcher.GetEnumOptions(group.Key, field.Key);
        return Random.Next(9) switch
        {
            0 when options != null => Part(Pick(options).Name),
            1 => Part(text),
            2 => text.Split(',')[0],
            3 => Pick(new[] { "1", "0", "1.0", "1e2", "-1", "abc", "true", "FALSE", "1, 2", "1,", ".5", "0,0,0,0", "NaN", "1e999" }),
            4 => "",
            5 => Random.Next(-3, 130).ToString(),
            _ => text
        };
    }

    // ---- Searches

    private static List<GparamQueryMatch> Find(GparamQueryRunner runner, IGparamQueryFilter query, List<GparamQuerySource> sources)
    {
        var run = runner.Start(query, sources, false, 0);
        SpinWait.SpinUntil(() => run.Done);
        return run.Found.ToList();
    }

    /// <summary>As the tools list it.</summary>
    private static string Label(GparamQueryMatch match) => match.GroupKey != null ? $"{match.FileEntry.Filename}  {match.Label}" : match.Label;

    /// <summary>As `GparamMassEditTool.GetMatchLabel` has it.</summary>
    private static string ShortLabel(GparamQueryMatch match)
    {
        var marker = $"[{match.ValueID}]";
        var at = match.Label.LastIndexOf($"{marker}  = ", StringComparison.Ordinal);
        return $"{match.FileEntry.Filename}  {(at >= 0 ? match.Label[..(at + marker.Length)] : match.Label)}";
    }

    /// <summary>The numbers that .NET writes with an exponent, as the page shows them.</summary>
    private static string Plain(string text) => Regex.Replace(text, @"(\d)(?:\.(\d+))?E([+-]\d+)", number =>
    {
        var (digits, by) = (number.Groups[1].Value + number.Groups[2].Value, int.Parse(number.Groups[3].Value));
        return by < 0 ? $"0.{new string('0', -by - 1)}{digits}" : digits.PadRight(by + 1, '0');
    });

    private static string Hash(IEnumerable<string> texts) => texts.Select(text => text + "\n").SelectMany(System.Text.Encoding.UTF8.GetBytes).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    /// <summary>All of a few, and a hash of the rest.</summary>
    private static object Listed(IEnumerable<string> of)
    {
        var texts = of.Select(Plain).ToList();
        return new { texts.Count, First = texts.Take(3).ToArray(), Hash = Hash(texts) };
    }

    private static object Show(GparamQueryValueTarget part, GparamQueryComparison comparison, string value, string value2) =>
        new { part = part.ToString(), comparison = comparison.ToString(), value, value2 };

    private object Search(GparamQueryRunner runner, GparamQueryMatcher matcher, List<GparamQuerySource> sources)
    {
        var from = Pick(sources).Gparam;
        var part = Pick(new[] { GparamQueryValueTarget.Value, GparamQueryValueTarget.Value, GparamQueryValueTarget.ID, GparamQueryValueTarget.TimeOfDay });
        var file = Chance(4) ? Part("test_a") : "";
        var group = Chance(3) ? GroupInput(matcher, from) : "";
        var field = Chance(3) ? FieldInput(matcher, from) : "";
        var isOfValues = !Chance(4);
        var value = isOfValues ? ValueInput(matcher, from, part) : "";
        var comparison = Pick(Enum.GetValues<GparamQueryComparison>());
        var value2 = isOfValues && comparison == GparamQueryComparison.Between ? ValueInput(matcher, from, part) : "";
        if ((file + group + field + value + value2).Trim() == "")
            group = "o";
        var exact = Chance(3);
        // As the tool makes it
        var query = new GparamQuery(file.Trim(), group.Trim(), field.Trim(), value.Trim(), exact, comparison, value2.Trim(), part);
        return new
        {
            Query = new { file, group, field, value = Show(part, comparison, value, value2), exact },
            Found = Listed(Find(runner, query, sources).Select(Label).ToList())
        };
    }

    // ---- Mass Edit

    private object Edit(ProjectEntry project, GparamQueryRunner runner, GparamQueryMatcher matcher, List<GparamQuerySource> sources)
    {
        var from = Pick(sources).Gparam;
        var group = Chance(3) ? GroupInput(matcher, from) : "";
        var field = Chance(3) ? FieldInput(matcher, from) : "";
        var conditions = Enumerable.Range(0, Random.Next(3)).Select(_ =>
        {
            var part = Pick(Enum.GetValues<GparamQueryValueTarget>());
            var comparison = Pick(Enum.GetValues<GparamQueryComparison>());
            return new GparamMassEditCondition(part, comparison, ValueInput(matcher, from, part), comparison == GparamQueryComparison.Between ? ValueInput(matcher, from, part) : "");
        }).ToList();
        var exact = Chance(3);
        var filter = new GparamMassEditFilter { Target = GparamMassEditTarget.Values, Group = group.Trim(), Field = field.Trim(), Conditions = conditions, Exact = exact };
        var matches = Find(runner, filter, sources);

        var steps = Enumerable.Range(0, Random.Next(1, 4)).Select(_ =>
        {
            var part = Pick(Enum.GetValues<GparamMassEditField>());
            var op = Pick(GparamMassEditStep.GetOperators(part));
            var target = part switch { GparamMassEditField.ID => GparamQueryValueTarget.ID, GparamMassEditField.TimeOfDay => GparamQueryValueTarget.TimeOfDay, _ => GparamQueryValueTarget.Value };
            return new GparamMassEditStep(part, op, Chance(3) ? Pick(new[] { "1", "2", "0", "0.5", "-1", "300", "1e30" }) : ValueInput(matcher, from, target).Trim());
        }).ToList();
        var planner = new GparamMassEditPlanner(project);
        var plan = planner.Plan(matches, steps);
        var offset = Pick(new[] { "1", "0", "-3", " 100 ", "+2", "1.5", "", "a", "2147483647" });
        var copies = planner.PlanDuplicates(matches, offset);
        return new
        {
            Query = new
            {
                target = "Values",
                scope = "AllFiles",
                file = "",
                group,
                field,
                conditions = conditions.Select(e => Show(e.Target, e.Comparison, e.Value, e.Value2)).ToArray(),
                exact
            },
            Found = Listed(matches.Select(Label)),
            Steps = steps.Select(step => new { field = step.Field.ToString(), @operator = step.Operator.ToString(), value = step.Value }).ToArray(),
            Changes = Listed(plan.Changes.Select(change => $"{ShortLabel(change.Match)}  {change.Field}: {change.OldText} -> {change.NewText}").ToList()),
            Values = plan.Values.Count,
            plan.FieldCount,
            plan.Unchanged,
            Skips = plan.Skips.GroupBy(skip => skip.Reason).Select(reason => new { Reason = Plain(reason.Key), Rows = Listed(reason.Select(skip => ShortLabel(skip.Match)).ToList()) }).ToArray(),
            Offset = offset,
            Copies = copies.InvalidOffset ? null : Listed(copies.Duplicates.Select(copy => $"{ShortLabel(copy.Match)}  -> [{copy.NewID}]").ToList()),
            Moved = copies.Duplicates.Count(copy => copy.NewID != copy.Match.ValueID + copies.Offset)
        };
    }
}
