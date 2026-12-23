using Microsoft.Extensions.Logging.Abstractions;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;

namespace Smithbox.Parity.MapSessionFuzzFixtures;

public sealed class MapSessionFuzz : IFixtureGenerator
{
    public string Crate => "ed-map";
    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    private const string MapName = "m24_01_00_00";
    private const string Out = "/home/user/setup/scratch/session-check";

    private static readonly (ProjectType Type, string Name)[] Games =
    [
        (ProjectType.DES, "des"), (ProjectType.DS1, "ds1"), (ProjectType.DS2S, "ds2s"), (ProjectType.BB, "bb"), (ProjectType.DS3, "ds3"),
        (ProjectType.SDT, "sdt"), (ProjectType.ER, "er"), (ProjectType.NR, "nr"), (ProjectType.AC6, "ac6"), (ProjectType.DB_NT, "db_nt"),
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= NullLoggerFactory.Instance;
        if (StudioCore.Smithbox.Instance == null)
        {
            var program = (StudioCore.Smithbox)RuntimeHelpers.GetUninitializedObject(typeof(StudioCore.Smithbox));
            program.CurrentBackend = RenderingBackend.OpenGL;
            StudioCore.Smithbox.Instance = program;
        }
        var seeds = int.Parse(Environment.GetEnvironmentVariable("FUZZ_SEEDS") ?? "300");
        var dump = Environment.GetEnvironmentVariable("FUZZ_DUMP");
        var root = typeof(MapSessionFuzz).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var maps = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-maps", "tests", "fixtures", "read"));
        foreach (var game in Games)
        {
            var original = DCX.Decompress(File.ReadAllBytes(Path.Join(maps, $"{game.Name}_original.msb.dcx"))).ToArray();
            var cases = Enumerable.Range(0, seeds).Select(seed => Case(game.Type, game.Name, original, seed, dump)).ToArray();
            File.WriteAllText($"{Out}/{game.Name}.json", JsonSerializer.Serialize(cases));
            Console.WriteLine($"{game.Name}: {cases.Sum(c => c.Count)} steps, " + string.Join(", ", cases.SelectMany(c => c).GroupBy(s => Class(s.Result)).Select(g => $"{g.Key} {g.Count()}")));
        }
        Angles();
    }

    private static string Class(string result) => result.Split('|')[0];

    private sealed record Edit(string Kind, int Index, int To, string Name, string Field);
    private sealed record Step(List<Edit> Edits, string Result);

    private static MapContainer NewContainer(ProjectType game)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        var view = (MapEditorView)RuntimeHelpers.GetUninitializedObject(typeof(MapEditorView));
        typeof(MapEditorView).GetField("<Project>k__BackingField", All)?.SetValue(view, project);
        typeof(MapEditorView).GetField("Project", All)?.SetValue(view, project);
        return new MapContainer(view, MapName);
    }

    private static string Hash(byte[] bytes)
    {
        var hash = 14695981039346656037UL;
        foreach (var b in bytes)
            hash = unchecked((hash ^ b) * 1099511628211UL);
        return $"ok|{bytes.Length}|{hash:x}";
    }

    private static IEnumerable<(string Path, Func<string> Get, Action<string> Set)> Slots(object entry)
    {
        foreach (var property in entry.GetType().GetProperties(BindingFlags.Instance | BindingFlags.Public))
        {
            if (property.GetCustomAttribute<MSBReference>() == null)
                continue;
            if (property.PropertyType == typeof(string))
                yield return (property.Name, () => (string)property.GetValue(entry), v => property.SetValue(entry, v));
            else if (property.GetValue(entry) is IList list)
                for (var i = 0; i < list.Count; i++)
                {
                    var at = i;
                    if (list[at] is string or null)
                        yield return ($"{property.Name}[{at}]", () => (string)list[at], v => list[at] = v);
                }
        }
    }

    private static readonly string[] Names = ["", " ", "c0000 {2}", "a {1} {2}", "ゴー", "h1 {12}x", "x\\y", "Ünï", "long name with many letters that goes over a few alignments", "removed", "\ud83d\ude00", "tab\tname", "ｶﾅ~\\"];
    private static readonly string[] Models = [null, "", "m1234", "M9999B2", "h0001B1", "zzz", "o1234", "AEG099_001", "aeg1", "c9999", "C1", "n000000", "l1", "O", "w", "dungeon", "m", "ｍ1", "é", "geom", "p1", "AEG", "_x"];

    private static void Do(MapContainer map, Edit edit)
    {
        var entity = (MsbEntity)map.Objects[edit.Index];
        switch (edit.Kind)
        {
            case "Copy":
                var entry = (IMsbEntry)entity.WrappedObject.GetType().GetMethod("DeepCopy", Type.EmptyTypes).Invoke(entity.WrappedObject, null);
                entry.Name = edit.Name;
                map.Objects.Insert(edit.To, new MsbEntity(null, map, entry, entity.Type));
                break;
            case "Set":
                if (edit.Field == "ModelName")
                    ((IMsbPart)entity.WrappedObject).ModelName = edit.Name;
                else if (edit.Field == "Name")
                    ((IMsbEntry)entity.WrappedObject).Name = edit.Name;
                else
                    Slots(entity.WrappedObject).First(s => s.Path == edit.Field).Set(edit.Name);
                break;
            default:
                map.Objects.RemoveAt(edit.Index);
                if (edit.Kind == "Move")
                    map.Objects.Insert(edit.To, entity);
                break;
        }
    }

    private static List<Step> Case(ProjectType game, string gameName, byte[] original, int seed, string dump)
    {
        var random = new Random(seed * 7919 + (int)game);
        var map = NewContainer(game);
        map.LoadMSB(MsbGameAdapter.For(game).Read(original));
        var steps = new List<Step>();
        var edits = new List<Edit>();
        string AnyName() => (map.Objects[random.Next(map.Objects.Count)].WrappedObject as IMsbEntry)?.Name ?? "";
        T Pick<T>(IList<T> from) => from[random.Next(from.Count)];

        for (var round = 0; round < 3; round++)
        {
            edits = [];
            for (var i = random.Next(1, 9); i > 0; i--)
            {
                var count = map.Objects.Count;
                var index = random.Next(count);
                var target = map.Objects[index].WrappedObject;
                Edit edit;
                switch (random.Next(12))
                {
                    case 0:
                        edit = new("Remove", index, 0, "", "");
                        break;
                    case 1 or 2 or 3:
                        edit = new("Move", index, random.Next(count), "", "");
                        break;
                    case 4 or 5 or 6:
                        if (target is not IMsbEntry)
                            continue;
                        edit = new("Copy", index, random.Next(count + 1), random.Next(3) switch { 0 => AnyName(), 1 => Pick(Names), _ => $"copy {i} of {index}" }, "");
                        break;
                    case 7:
                        if (target is not IMsbEntry)
                            continue;
                        edit = new("Set", index, 0, random.Next(2) == 0 ? AnyName() : Pick(Names), "Name");
                        break;
                    case 8 or 9:
                        var part = map.Objects.FindIndex(index, o => o.WrappedObject is IMsbPart);
                        if (part < 0)
                            continue;
                        edit = new("Set", part, 0, random.Next(3) == 0 ? Pick(Models) : ((IMsbPart)Pick(map.Objects.Where(o => o.WrappedObject is IMsbPart).ToList()).WrappedObject).ModelName, "ModelName");
                        break;
                    default:
                        var slots = Slots(target).ToList();
                        if (slots.Count == 0)
                            continue;
                        edit = new("Set", index, 0, random.Next(8) switch { 0 => null, 1 => "", 2 => Pick(Names), _ => AnyName() }, Pick(slots).Path);
                        break;
                }
                try
                {
                    Do(map, edit);
                }
                catch (TargetInvocationException)
                {
                    // DeepCopy of the C# fails for some entries
                    continue;
                }
                edits.Add(edit);
            }
            for (var tries = 0; tries < 60; tries++)
            {
                string result;
                List<Edit> next = [];
                try
                {
                    var msb = MsbGameAdapter.For(game).CreateForWrite(original);
                    map.SerializeToMSB(msb, game);
                    var bytes = msb.Write(DCX.Type.None);
                    result = Hash(bytes);
                    if (dump == $"{gameName}/{seed}/{steps.Count}")
                        File.WriteAllBytes($"{Out}/dump.msb", bytes);
                }
                catch (MSB.MissingReferenceException e)
                {
                    var at = map.Objects.FindIndex(o => o.WrappedObject == e.Referrer);
                    result = $"missing|{at}|{e.ReferreeName}|{e.Message}";
                    var entry = map.Objects[at].WrappedObject;
                    next.AddRange(Slots(entry).Where(s => s.Get() == e.ReferreeName).Select(s => new Edit("Set", at, 0, null, s.Path)));
                    if (next.Count == 0 && (entry as IMsbPart)?.ModelName == e.ReferreeName)
                        next.Add(new Edit("Set", at, 0, null, "ModelName"));
                }
                catch (Exception e)
                {
                    result = $"{e.GetType().Name}|{e.Message}";
                }
                steps.Add(new(edits, result));
                if (next.Count == 0)
                    break;
                foreach (var edit in next)
                    Do(map, edit);
                edits = next;
            }
            if (!steps[^1].Result.StartsWith("ok"))
                break;
        }
        return steps;
    }

    private static void Angles()
    {
        var random = new Random(5);
        using var output = new StreamWriter($"{Out}/angles.txt");
        for (var i = 0; i < 20000; i++)
        {
            var angle = (i % 5) switch
            {
                0 => random.NextSingle() * 720 - 360, 1 => random.Next(-720, 720), 2 => random.Next(-1440, 1440) / 4f,
                3 => BitConverter.Int32BitsToSingle(random.Next()), _ => MathF.BitIncrement(random.Next(-8, 8) * 45f),
            };
            if (i % 10 >= 5)
                angle = -angle;
            var file = new MSBB();
            file.Events.Add(new MSBB.Event.MapOffset { RotationY = angle });
            var map = NewContainer(ProjectType.BB);
            map.LoadMSB(file);
            var rotation = ((MapTransformNode)map.MapOffsetNode.WrappedObject).Rotation;
            output.WriteLine($"{BitConverter.SingleToInt32Bits(angle):x} {BitConverter.SingleToInt32Bits(rotation.X):x} {BitConverter.SingleToInt32Bits(rotation.Y):x} {BitConverter.SingleToInt32Bits(rotation.Z):x}");
        }
    }
}
