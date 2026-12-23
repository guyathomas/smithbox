using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Editors.TimeActEditor;
using StudioCore.Interface;
using System.Buffers.Binary;
using System.Globalization;
using System.Reflection;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ScriptTaeDataFixtures;

/// <summary>
/// Small projects of every game: their files, the time acts C# lists and compares with the game's, a few edits, and the
/// files C# saves then. Also the metadata of the events, the names, and events matched with those of another version.
/// </summary>
public sealed class ScriptTaeData : IFixtureGenerator
{
    public string Crate => "ed-tae";

    /// <param name="Split">What the name of an anibnd split off from c0000 ends with. The games' own have it.</param>
    private sealed record Game(ProjectType Type, TAE.TAEFormat Format, bool BigEndian, DCXType Compression, string Chr, string Split, string Asset)
    {
        public bool IsEarly => Type is ProjectType.DES or ProjectType.DS1 or ProjectType.DS1R;
        public int Size => IsEarly ? 10000 : 1000000;
        /// <summary>The later games have a marker in their anibnds and the time acts at other IDs.</summary>
        public bool IsMarked => Type is not (ProjectType.DES or ProjectType.DS1 or ProjectType.BB);
        public int FirstFile => IsMarked ? 5000000 : 3000000;
        public string Name => Type.ToString().ToLowerInvariant();
    }

    private static readonly Game[] Games =
    [
        new(ProjectType.DES, TAE.TAEFormat.DES, true, DCXType.DCX_DFLT_10000_24_9, "chr/c0000/c0000", "_a0x", "obj/o0100"),
        new(ProjectType.DS1, TAE.TAEFormat.DS1, false, DCXType.DCX_DFLT_10000_24_9, "chr/c0000", "_a00_hi", "obj/o0100"),
        new(ProjectType.DS1R, TAE.TAEFormat.DS1, false, DCXType.DCX_DFLT_10000_24_9, "chr/c0000", "_a00_hi", "obj/o0100"),
        new(ProjectType.BB, TAE.TAEFormat.DS3, false, DCXType.DCX_DFLT_10000_44_9, "chr/c0000", "_a00_hi", "obj/o000100"),
        new(ProjectType.DS3, TAE.TAEFormat.DS3, false, DCXType.DCX_DFLT_10000_44_9, "chr/c0000", "_a00_hi", "obj/o000100"),
        new(ProjectType.SDT, TAE.TAEFormat.SDT, false, DCXType.DCX_DFLT_10000_44_9, "chr/c0000", "_a000_hi", "obj/o000001"),
        new(ProjectType.ER, TAE.TAEFormat.SDT, false, DCXType.DCX_DFLT_11000_44_9_15, "chr/c0000", "_a00_hi", "asset/aeg/aeg001/aeg001_003"),
        new(ProjectType.NR, TAE.TAEFormat.SDT, false, DCXType.DCX_ZSTD, "chr/c0000", "_a00_hi", "asset/aeg/aeg001/aeg001_003"),
        new(ProjectType.AC6, TAE.TAEFormat.SDT, false, DCXType.DCX_DFLT_11000_44_9_15, "chr/c0000", "_a000_00", "asset/environment/geometry/aeg000_100"),
        new(ProjectType.DB_NT, TAE.TAEFormat.SDT, false, DCXType.DCX_ZSTD, "chr/c0000", "_a000_hi", "asset/aeg/aeg095/aeg095_100"),
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptTaeData).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        // The contents of the animation files don't matter here
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));

        foreach (var game in Games)
        {
            var temp = Directory.CreateTempSubdirectory("ScriptTaeData").FullName;
            try
            {
                fixtures.Json($"tae_data/{game.Name}.json", Run(game, temp));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
        fixtures.Json("tae_data/rules.json", Games.ToDictionary(g => g.Name, Rules));
        fixtures.Json("tae_data/matches.json", Matches());
    }

    // ---- Projects ----

    private static object Run(Game game, string temp)
    {
        var templates = Template(game);
        var random = new Random((int)game.Type);
        foreach (var (path, bytes) in GameFiles(game, templates, random))
            Put(Path.Join(temp, "game", path), bytes);
        foreach (var (path, bytes) in ProjectFiles(game, templates, random, temp))
            Put(Path.Join(temp, "project", path), bytes);
        var inputs = Read(temp);

        var entry = Open(game, temp);
        var bank = entry.Handler.TimeActData.PrimaryBank;
        var loaded = Dump(entry);
        var lookups = Lookups(game, bank);
        var edits = Edit(game, entry, templates);
        var edited = Dump(entry);
        var issues = bank.GetAllSources().SelectMany(TimeActSaveCheck.Check).Select(i => $"{i.Message}|{i.Fix?.GetType().Name}").ToArray();
        foreach (var source in bank.GetAllSources())
            source.SaveTimeActs();
        var saved = Dump(entry);
        var files = Read(temp).Where(f => !f.Key.EndsWith(".prev") && inputs.GetValueOrDefault(f.Key) != f.Value).ToDictionary();
        return new { Files = inputs, Loaded = loaded, Lookups = lookups, Edits = edits, Edited = edited, Issues = issues, Saved = saved, SavedFiles = files };
    }

    private static ProjectEntry Open(Game game, string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = game.Type, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);
        var data = entry.Handler.TimeActData = new TimeActData(entry);
        data.Setup().Wait();
        while (data.PrimaryBank.IsScanning)
            Thread.Sleep(5);
        foreach (var source in data.PrimaryBank.GetAllSources())
        {
            source.PopulateTimeActList();
            foreach (var timeAct in source.TimeActs)
                timeAct.Load();
            source.Vanilla.GetEntryDiff(source.TimeActs[0]);
            while (source.Vanilla.IsReading)
                Thread.Sleep(5);
        }
        return entry;
    }

    private static Dictionary<string, byte[]> GameFiles(Game game, TAE.Template.BankTemplate templates, Random random)
    {
        var size = game.Size;
        var first = NewTae(game, templates, random, 0, Plain(3000), Plain(3001), Plain(3002), Plain(20), Plain(3010));
        var other = NewTae(game, templates, random, 33, Plain(3000), Imports(3001, 33 * size + 3000), ImportsAll(3002, 33 * size + 3000),
            Imports(3003, 3000), Imports(3004, 33 * size + 3009), Plain(3005));
        var main = new List<BinderFile>
        {
            Entry(game, 1000000, "skeleton.hkx", Text("skeleton")),
            Entry(game, Hkx(game, 20), "hkx/a00_0020.hkx", Tagfile(77)),
            Entry(game, Hkx(game, 3000), "hkx/a00_3000.hkx", Text("a00_3000")),
            Entry(game, Hkx(game, 33 * size + 3000), "hkx/a33_3000.hkx", Text("a33_3000")),
            Entry(game, game.FirstFile, "tae/a000.tae", first.Write()),
            // Not every category is used
            Entry(game, game.FirstFile + 1, "tae/a001.tae", []),
            Entry(game, game.FirstFile + 33, "tae/a033.tae", other.Write()),
            Entry(game, 7000000, "c0000.compendium", Compendium(77, 78)),
        };
        // No marker that a Havok file of the later games could be taken for
        if (game.IsEarly)
            main[0].ID = 1000001;
        if (game.IsMarked)
            main.Add(Entry(game, 9999999, "marker.txt", Text("1")));
        var split = new List<BinderFile>
        {
            Entry(game, Hkx(game, 3000), "hkx/a00_3000.hkx", Text("a00_3000")),
            Entry(game, Hkx(game, 3001), "hkx/a00_3001.hkx", Text("a00_3001")),
        };
        var ofAsset = NewTae(game, templates, random, 0, Plain(0), Plain(1));
        var nested = new List<BinderFile>
        {
            Entry(game, Hkx(game, 0), "hkx/a00_0000.hkx", Text("asset")),
            Entry(game, 3000000, "tae/a00.tae", ofAsset.Write()),
        };
        var asset = Path.GetFileName(game.Asset);
        var container = new List<BinderFile>
        {
            Entry(game, 200, $"{asset}.flver", Text("model")),
            Entry(game, 400, $"{asset}.anibnd", Write(game, nested, DCXType.None)),
        };
        return new()
        {
            [$"{game.Chr}.anibnd.dcx"] = Write(game, main),
            [$"{game.Chr}{game.Split}.anibnd.dcx"] = Write(game, split),
            [$"{game.Asset}.{(game.Asset.StartsWith("obj") ? "objbnd" : "geombnd")}.dcx"] = Write(game, container),
        };
    }

    /// <summary>c0000 with changes, c3000 with animations of its own, and c3001 that plays those of c3000.</summary>
    private static Dictionary<string, byte[]> ProjectFiles(Game game, TAE.Template.BankTemplate templates, Random random, string temp)
    {
        var size = game.Size;
        var path = $"{game.Chr}.anibnd.dcx";
        var main = ReadFiles(File.ReadAllBytes(Path.Join(temp, "game", path)), game);
        var a000 = main.First(f => f.ID == game.FirstFile);
        var changed = TAE.Read(a000.Bytes);
        // An added, a removed and two changed animations. What is left has moved
        changed.Animations.RemoveAll(a => a.ID == 3010);
        changed.Animations.Insert(0, NewAnimation(game, templates, random, Plain(10), 0));
        var second = changed.Animations.First(a => a.ID == 3001);
        second.Events.RemoveAt(1);
        second.Events[0].StartTime += 1;
        second.Events.Add(NewEvent(game, templates, random));
        second.Events[^1].Group = second.EventGroups.LastOrDefault();
        changed.Animations.First(a => a.ID == 3002).AnimFileName = "another.hkt";
        a000.Bytes = changed.Write();

        var folder = Path.GetDirectoryName(Path.GetDirectoryName(game.Chr)) == "" ? "chr" : "chr/{0}";
        string Chr(string name) => $"{string.Format(folder, name)}/{name}.anibnd.dcx";
        var files = new Dictionary<string, byte[]> { [path] = Write(game, main) };
        var enemy = new List<BinderFile>
        {
            Entry(game, Hkx(game, 3000), "hkx/a00_3000.hkx", Text("enemy")),
            Entry(game, Hkx(game, size + 3000), "hkx/a01_3000.hkx", Text("enemy 1")),
            Entry(game, Hkx(game, size + 3001), "hkx/a01_3001.hkx", Text("enemy 2")),
        };
        for (var i = 0; i < 3; i++)
        {
            var tae = NewTae(game, templates, random, i, Plain(i * size + 3000), Plain(i * size + 3001), Imports(i * size + 3005, size + 3000));
            enemy.Add(Entry(game, game.FirstFile + i, $"tae/a00{i}.tae", tae.Write()));
        }
        if (game.IsMarked)
            enemy.Add(Entry(game, 9999999, "marker.txt", Text("1")));
        // Some binders have each file compressed by itself, and a file that is added is too
        if (game.Type is ProjectType.SDT)
        {
            foreach (var file in enemy)
            {
                file.Flags |= Binder.FileFlags.Compressed;
                file.CompressionType = game.Compression;
            }
        }
        files[Chr("c3000")] = Write(game, enemy);
        var variant = NewTae(game, templates, random, 0, Plain(3000), Plain(4000));
        files[Chr("c3001")] = Write(game, [Entry(game, 3000000, "tae/a000.tae", variant.Write())]);
        // Without time acts, so it isn't listed
        files[Chr("c3002")] = Write(game, [Entry(game, 1000000, "skeleton.hkx", Text("skeleton"))]);
        if (game.Type is ProjectType.AC6)
        {
            var actions = NewTae(game, templates, random, 0, Plain(1), Plain(100), Plain(10000000));
            files["chr/c3000.behbnd.dcx"] = Write(game, [Entry(game, 7010000, "tae_action/c3000.tae", actions.Write())]);
        }
        return files;
    }

    /// <summary>The Rust test makes the same ones.</summary>
    private static object Edit(Game game, ProjectEntry entry, TAE.Template.BankTemplate templates)
    {
        var bank = entry.Handler.TimeActData.PrimaryBank;
        var sources = bank.GetAllSources().Where(s => !s.IsActionSource).ToDictionary(s => s.Name);
        var player = sources["c0000"];

        // An event moves out of order, so that its animation has to be written again
        var first = player.TimeActs[0];
        first.TimeAct.Animations[1].Events[0].StartTime = 0.75f;
        first.TimeAct.Animations.Reverse(0, 2);
        // New groups are those that the game has
        var regrouped = first.TimeAct.Animations.First(a => a.ID == 3000);
        var hadGroups = regrouped.EventGroups.Count;
        var groups = regrouped.Events.Select(e => TimeActEventGroups.Create(regrouped, e.Type, Groups(game))).ToList();
        regrouped.EventGroups = groups.Where(g => g != null).ToList();
        for (var i = 0; i < groups.Count; i++)
            regrouped.Events[i].Group = groups[i];
        first.IsDirty = true;

        var original = player.TimeActs.First(t => t.BindIndex == 33);
        var index = player.GetFreeBindIndex(original);
        var copy = original.Duplicate(player.FormatTimeActName(index), index);
        var duplicated = TimeActDuplicateAnimationFiles.Prepare(player, original, copy);
        player.InsertTimeAct(copy);
        foreach (var action in duplicated.Actions)
            action.Execute();
        using (var files = TimeActAnimationFiles.Open(player, false))
            Import(player, files, 3000, Text("imported"));

        var enemy = sources["c3000"];
        using (var files = TimeActAnimationFiles.Open(enemy, false))
        {
            Import(enemy, files, game.Size + 3005, Text("new in 1"));
            Import(enemy, files, 7L * game.Size + 1, Text("new category"));
        }
        // It keeps its full IDs, two of its animations get the same one, and an event loses its group
        var renamed = enemy.TimeActs[1];
        renamed.TimeAct.Animations[1].ID = renamed.TimeAct.Animations[0].ID;
        renamed.TimeAct.Animations[0].Events[0].Group = null;
        renamed.Rename(enemy.FormatTimeActName(999), 999);
        enemy.ResortTimeAct(renamed);
        enemy.RemoveTimeAct(enemy.TimeActs[1]);

        var asset = bank.GetAssets().Single().TimeActs[0];
        asset.TimeAct.Animations[0].Events.RemoveAt(0);
        asset.IsDirty = true;
        return new
        {
            Regrouped = $"{hadGroups} {string.Join(",", regrouped.EventGroups.Select(g => g.GroupType))}",
            Index = index,
            duplicated.Copied,
            duplicated.Kept,
            duplicated.Missing,
            duplicated.Retargeted,
            Pending = sources.Values.ToDictionary(s => s.Name, s => s.PendingAnimationFiles.Values.OrderBy(p => p.ID)
                .Select(p => $"{p.ID} {Encoding.ASCII.GetString(p.Bytes)} {string.Join(",", p.BinderPaths)}").ToArray())
        };
    }

    private static void Import(TimeActContainerWrapper source, TimeActAnimationFiles files, long id, byte[] bytes) =>
        source.PendingAnimationFiles[id] = new TimeActPendingAnimationFile(id, bytes, files.GetImportBinderPaths(id));

    private static object[] Dump(ProjectEntry entry) => entry.Handler.TimeActData.PrimaryBank.GetAllSources().Select(source => (object)new
    {
        source.Name,
        source.SourcePath,
        Model = source.Path,
        Kind = source.ListType.ToString(),
        source.DisplayName,
        IsUnsaved = source.HasUnsavedTimeActs,
        source.Vanilla.GameHasSource,
        Entries = source.TimeActs.Select(timeAct =>
        {
            var diff = source.Vanilla.GetEntryDiff(timeAct, true);
            return new
            {
                timeAct.Name,
                timeAct.BinderID,
                timeAct.BindIndex,
                timeAct.BinderFileName,
                timeAct.IsDirty,
                Free = source.GetFreeBindIndex(timeAct),
                Status = source.Vanilla.GetEntryDiff(timeAct).Status.ToString(),
                Diff = $"{diff.Status} {diff.HeaderChanged} {diff.ModifiedAnimations} {diff.AddedAnimations} {string.Join(",", diff.RemovedAnimations.Select(a => a.ID))}",
                Animations = timeAct.TimeAct.Animations.Select(a => $"{a.ID} {source.GetAnimationName(timeAct, a)} {Describe(source, timeAct, a)}").ToArray()
            };
        }).ToArray()
    }).ToArray();

    private static string Describe(TimeActContainerWrapper source, TimeActEntry entry, TAE.Animation animation)
    {
        var diff = source.Vanilla.GetAnimationDiff(entry, animation);
        if (diff.Status is not TimeActVanillaStatus.Modified)
            return diff.Status.ToString();
        var events = diff.EventsChanged ? Describe(source.Vanilla.GetEventMatch(entry, animation), animation.Events, diff.Vanilla.Events) : "";
        return $"Modified {diff.MiniHeaderChanged} {diff.FileNameChanged} {diff.EventsChanged} {diff.GroupsChanged} {events}";
    }

    /// <summary>The place in the other version of each event, with "=" when it is the same, then those that are gone.</summary>
    private static string Describe(TimeActEventMatch match, List<TAE.Event> current, List<TAE.Event> other) =>
        string.Join(",", current.Select(e => match.Matches.TryGetValue(e, out var pair) ? $"{other.IndexOf(pair)}{(match.Same.Contains(e) ? "=" : "")}" : "+"))
        + "|" + string.Join(",", match.Removed.Select(e => other.IndexOf(e)));

    /// <summary>What a source tells about IDs, files and links.</summary>
    private static object Lookups(Game game, TimeActBank bank)
    {
        var size = game.Size;
        long[] ids = [0, 1, 20, 3000, 3001, 3002, 3005, 33L * size + 3000, 33L * size + 3001, 5L * size, size + 3000, size + 3001, size + 9000];
        var result = new Dictionary<string, object>();
        foreach (var source in bank.GetAllSources())
        {
            foreach (var isShared in new[] { false, true })
            {
                using var files = TimeActAnimationFiles.Open(source, isShared);
                var own = ids.Select(id => $"{id} {files.IsStored(id)} {files.GetFileName(id)} {(files.TryRead(id, out var bytes) ? Hash(bytes) : "-")} "
                    + $"{string.Join(",", files.GetImportBinderPaths(id))}").ToArray();
                result[$"{source.DisplayName}{(isShared ? " shared" : "")}"] = new
                {
                    files.SetName,
                    files.HasAnimationFiles,
                    Stored = string.Join(",", files.StoredIDs.Order()),
                    Files = own,
                    Binder = files.FindBinderPath($"{source.Name}.ANIBND.dcx"),
                    // One ID that the compendium of c0000 has, and one that it doesn't
                    Lacks = new[] { 77UL, 5UL }.Select(id => files.LacksTypes(Tagfile(id), [source.SourcePath])).ToArray()
                };
            }
            var links = source.TimeActs.SelectMany(t => t.TimeAct.Animations.Select(a => (t, a)));
            result[$"{source.DisplayName} links"] = new
            {
                Importers = links.Select(l => $"{source.GetAnimationName(l.t, l.a)}: " + string.Join(", ", source.ReverseLinks.GetImporters(l.t, l.a)
                    .Select(i => $"{source.GetAnimationName(i.Entry, i.Animation)} {i.ImportsEvents}"))).ToArray(),
                Identical = new[] { false, true }.Select(sameTimes => links.Sum(l => l.a.Events.Sum(e => source.ReverseLinks.FindIdenticalEvents(e, sameTimes).Count))).ToArray(),
                Copied = links.Select(l => new TimeActCopiedAnimation(source, l.t, l.a)).Select(c => $"{c.Name} {c.GetFileName("NEW")} {c.GetImportedID()}").ToArray()
            };
        }
        return result;
    }

    // ---- Names and layouts ----

    private static object Rules(Game game)
    {
        var temp = Directory.CreateTempSubdirectory("ScriptTaeData").FullName;
        try
        {
            var entry = Open(game, temp);
            var data = entry.Handler.TimeActData;
            TimeActContainerWrapper Source(string name, string path) => TimeActContainerWrapper.ForFile(entry, name, path, entry.VFS.FS);
            var character = Source("c0000", "/chr/c0000.anibnd.dcx");
            var asset = Source("o0100", "/obj/o0100.objbnd.dcx");
            var behavior = Source("c0000", "/chr/c0000.behbnd.dcx");
            var result = new Dictionary<string, object>();
            foreach (var (name, source) in new[] { ("character", character), ("asset", asset), ("behavior", behavior) })
            {
                result[name] = new
                {
                    Kind = source.ListType.ToString(),
                    Names = new long[] { 0, 7, 3000, 9999, 10000, 123456, 999999, 1000000, 33003000, 999003000, 1000000000 }.Select(id => $"{source.FormatAnimationName(id)} {source.GetAnimationBinderID(id)}").ToArray(),
                    Ids = new[] { (-1, "a.hkx"), (5, "a.HKX.dcx"), (5, "a.tae"), (999999, "a.hkx"), (1000000, "a.hkx"), (1000000000, "a.hkx"), (1033003000, "a.hkx") }
                        .Select(f => source.TryGetAnimationID(f.Item1, f.Item2, out var id) ? id : -1).ToArray(),
                    Checks = new[] { "a000", "a123", "a299", "a300", "a600", "a998", "a999", "a00", "a0000", "b000", "", "A000" }.Select(n => source.ValidateTimeActName(n)).ToArray(),
                };
            }

            // The defs, with what is known of each event
            foreach (var source in new[] { character, asset })
            {
                var template = data.GetTemplate(source);
                result[$"{source.Name} events"] = template?.Values.OrderBy(e => e.ID).Select(e => $"{e.ID} {Hash(Encoding.UTF8.GetBytes(DescribeEvent(data, e)))}").ToArray() ?? [];
            }
            var groups = data.GetGroupMap();
            result["groups"] = $"{groups.EventsNeedGroups} " + string.Join(" ", Enumerable.Range(0, 1000).Select(t => (t, groups.Find(t))).Where(t => t.Item2 != null).Select(t => $"{t.t}:{t.Item2.GroupType}"));
            result["letters"] = string.Join(" ", Enumerable.Range(0, 100).Select(t => (t, data.GetSoundTypeLetter(t))).Where(t => t.Item2 != null).Select(t => $"{t.t}:{t.Item2}"));

            // Events that their layout doesn't fit
            var odd = new List<string>();
            var random = new Random(5);
            var timeAct = new TimeActEntry("a000", 0, 0, new TAE { Format = game.Format, BigEndian = game.BigEndian, Animations = [], Flags = [1, 0, 1, 2, 2, 1, 1, 1] }.Write(), null, 0, 0);
            timeAct.Load();
            var characters = data.GetTemplate(character);
            foreach (var layout in characters.Values.OrderBy(e => e.ID).Append(null))
            {
                // One value in each byte, so that it shows which field it is in
                var bytes = new byte[Math.Max(4, (layout?.GetAllParametersByteCount() ?? 0) + 4 * random.Next(3) - 4)];
                for (var i = 0; i < bytes.Length; i++)
                    bytes[i] = (byte)(random.Next(4) == 0 ? i % 3 : 0);
                var evt = new TAE.Event(0, 1, layout?.ID ?? 98765, 0, bytes, game.BigEndian);
                var why = timeAct.DescribeTemplateMismatch(evt, characters);
                var text = $"{evt.Type} {Convert.ToHexString(bytes)} {why}";
                if (characters.TryGetValue(evt.Type, out var known) && timeAct.TryPreviewForcedTemplate(evt, known, out var changes, out _))
                    text += " " + string.Join(";", changes.Select(c => $"{c.Offset},{c.Old},{c.New},{c.Field},{c.IsFixedValue}"));
                if (why != null)
                    odd.Add(text);
            }
            result["odd"] = odd.Where((_, i) => i % 6 == 0 || i == odd.Count - 1).ToArray();
            return result;
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static string DescribeEvent(TimeActData data, TAE.Template.EventTemplate layout)
    {
        var evt = new TAE.Event(0, 1, (int)layout.ID, 0, new byte[layout.GetAllParametersByteCount()], false);
        evt.ApplyTemplate(false, layout, true);
        var text = new StringBuilder($"{layout.Name} {layout.GetAllParametersByteCount()} {data.GetSimulationRole(evt)} {data.GetAnimationBase(evt)} {data.GetAnimationStep(evt)}");
        foreach (var parameter in layout.Values)
        {
            text.Append($"\n{parameter.Name}");
            if (data.GetFieldMeta(evt, parameter.Name) is { } meta)
                text.Append($"|{meta.ParamRef}|{meta.Alias}|{meta.ProjectEnum}|{meta.BehaviorRef}|{meta.IsBool}|{meta.Obsolete}|{meta.Separator}|{meta.DefaultValue}");
            if (data.GetFieldAnnotation(evt, parameter.Name) is { } annotation)
                text.Append($"|{annotation.Name}|{annotation.Description}");
            text.Append($"|{string.Join(",", parameter.EnumEntries?.Keys ?? Enumerable.Empty<string>())}");
        }
        foreach (var alias in Enum.GetValues<ProjectAliasType>())
        {
            if (data.GetAliasParameter(evt, alias) is { } name)
                text.Append($"\n{alias}={name}");
        }
        return text.ToString();
    }

    // ---- Matches ----

    /// <summary>Lists of events with many twins: "type start end unk04 parameters".</summary>
    private static object[] Matches()
    {
        var random = new Random(99);
        TAE.Event New()
        {
            var bytes = new byte[8];
            bytes[0] = (byte)random.Next(3);
            bytes[5] = (byte)random.Next(2);
            return new TAE.Event(random.Next(4), 10 + random.Next(3), random.Next(3), random.Next(2), bytes, false);
        }
        string Text(TAE.Event e) => $"{e.Type} {e.StartTime} {e.EndTime} {e.Unk04} {Convert.ToHexString(e.GetParameterBytes(false))}";
        return Enumerable.Range(0, 200).Select(_ =>
        {
            var other = Enumerable.Range(0, random.Next(9)).Select(_ => New()).ToList();
            var current = new List<TAE.Event>();
            foreach (var evt in other)
            {
                if (random.Next(4) == 0)
                    current.Add(New());
                if (random.Next(5) == 0)
                    continue;
                var clone = evt.GetClone(false);
                if (random.Next(3) == 0)
                    clone.StartTime += 0.5f;
                if (random.Next(6) == 0)
                    clone.Unk04++;
                current.Add(clone);
            }
            if (current.Count > 2 && random.Next(3) == 0)
                current.Reverse(0, 2);
            return (object)new
            {
                Current = current.Select(Text).ToArray(),
                Other = other.Select(Text).ToArray(),
                Match = Describe(TimeActCompare.MatchEvents(current, other, false), current, other)
            };
        }).ToArray();
    }

    // ---- Files ----

    private sealed record Kind(long Id, long Import = -1, bool WithEvents = false);
    private static Kind Plain(long id) => new(id);
    private static Kind Imports(long id, long other) => new(id, other);
    private static Kind ImportsAll(long id, long other) => new(id, other, true);

    private static TAE.Template.BankTemplate Template(Game game)
    {
        var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game.Type } };
        return new TimeActData(entry).GetTemplate(TimeActContainerWrapper.ForFile(entry, "c0000", "/chr/c0000.anibnd.dcx", null));
    }

    private static TAE NewTae(Game game, TAE.Template.BankTemplate templates, Random random, int category, params Kind[] animations) => new()
    {
        Format = game.Format,
        BigEndian = game.BigEndian,
        ID = 200000 + category,
        Flags = [1, 0, 1, 2, 2, 1, 1, 1],
        EventBank = templates.ID,
        SkeletonName = "skeleton.hkt",
        SibName = "c0000.sib",
        Animations = animations.OrderBy(a => a.Id).Select(a => NewAnimation(game, templates, random, a, category)).ToList()
    };

    private static TAE.Animation NewAnimation(Game game, TAE.Template.BankTemplate templates, Random random, Kind kind, int category)
    {
        TAE.Animation.AnimMiniHeader header = kind.WithEvents
            ? new TAE.Animation.AnimMiniHeader.ImportOtherAnim { ImportFromAnimID = (int)kind.Import }
            : new TAE.Animation.AnimMiniHeader.Standard { IsLoopByDefault = kind.Id % 2 == 0, ImportsHKX = kind.Import >= 0, ImportHKXSourceAnimID = (int)kind.Import };
        var full = kind.Id >= game.Size ? kind.Id : (long)category * game.Size + kind.Id;
        var name = game.IsEarly ? $"A{full / game.Size:D2}_{full % game.Size:D4}" : $"A{full / game.Size:D3}_{full % game.Size:D6}";
        var animation = new TAE.Animation(kind.Id, header, $"{name}.hkt");
        for (var i = 0; i < 4; i++)
        {
            var evt = NewEvent(game, templates, random);
            // The animations of the oldest games have none
            if (!game.IsEarly)
            {
                animation.EventGroups.Add(new TAE.EventGroup(Groups(game).Find(evt.Type)?.GroupType ?? evt.Type));
                evt.Group = animation.EventGroups[^1];
            }
            animation.Events.Add(evt);
        }
        return animation;
    }

    private static readonly Dictionary<ProjectType, TimeActGroupLookup> GroupMaps = [];

    private static TimeActGroupLookup Groups(Game game)
    {
        if (!GroupMaps.TryGetValue(game.Type, out var groups))
        {
            var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game.Type } };
            GroupMaps[game.Type] = groups = new TimeActData(entry).GetGroupMap();
        }
        return groups;
    }

    /// <summary>Of a few types, so that some are the same. The groups of type 129 have another type in most games.</summary>
    private static TAE.Event NewEvent(Game game, TAE.Template.BankTemplate templates, Random random)
    {
        var layouts = templates.Values.Where(t => t.ID < 900 && t.GetAllParametersByteCount() > 0).OrderBy(t => t.ID).Take(4)
            .Concat(templates.Values.Where(t => t.ID == 129 && t.GetAllParametersByteCount() > 0)).ToArray();
        var layout = layouts[random.Next(layouts.Length)];
        // As the format pads them
        var step = game.Format is TAE.TAEFormat.DS1 ? 4 : 16;
        var bytes = new byte[(layout.GetAllParametersByteCount() + step - 1) / step * step];
        var evt = new TAE.Event(random.Next(4) * 0.5f, 3 + random.Next(2), (int)layout.ID, 0, bytes, game.BigEndian);
        evt.ApplyTemplate(game.BigEndian, layout, true);
        return new TAE.Event(evt.StartTime, evt.EndTime, evt.Type, 0, evt.GetParameterBytes(game.BigEndian), game.BigEndian);
    }

    private static int Hkx(Game game, long id) => (int)(game.IsEarly ? id : 1000000000 + id);

    // C# takes the names apart as the system it runs on does, so they have no backslashes here
    private static BinderFile Entry(Game game, int id, string name, byte[] bytes) => new(Binder.FileFlags.Flag1, id, $"N:/GAME/data/{name}", bytes);

    private static byte[] Write(Game game, List<BinderFile> files) => Write(game, files, game.Compression);

    private static byte[] Write(Game game, List<BinderFile> files, DCXType compression)
    {
        files = files.OrderBy(f => f.ID).ToList();
        return game.IsEarly ? new BND3 { Files = files, Version = "07D7R6" }.Write(compression) : new BND4 { Files = files, Version = "07D7R6" }.Write(compression);
    }

    private static List<BinderFile> ReadFiles(byte[] data, Game game) => game.IsEarly ? BND3.Read(data).Files : BND4.Read(data).Files;

    private static byte[] Text(string text) => Encoding.ASCII.GetBytes(text);

    /// <summary>A Havok file without objects that takes its types from this compendium.</summary>
    private static byte[] Tagfile(ulong compendium) => Section("TAG0", true, [.. Section("SDKV", false, Text("20160200")), .. Section("TCRF", false, BitConverter.GetBytes(compendium))]);

    private static byte[] Compendium(params ulong[] ids) => Section("TCM0", true, [.. Section("SDKV", false, Text("20160200")), .. Section("TCID", false, ids.SelectMany(BitConverter.GetBytes).ToArray())]);

    private static byte[] Section(string name, bool hasSections, byte[] data)
    {
        var size = new byte[4];
        BinaryPrimitives.WriteUInt32BigEndian(size, (uint)(data.Length + 8) | (hasSections ? 0u : 0x40000000u));
        return [.. size, .. Text(name), .. data];
    }

    private static void Put(string path, byte[] data)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        File.WriteAllBytes(path, data);
    }

    private static SortedDictionary<string, string> Read(string folder) => new(Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(folder, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f))), StringComparer.Ordinal);

    private static string Hash(IEnumerable<byte> data) => data.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    /// <summary>Shows what C# couldn't load or save.</summary>
    private sealed class ErrorLog : ILoggerProvider, ILogger
    {
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Warning;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (IsEnabled(level))
                Console.Error.WriteLine($"{format(state, error)} {error}");
        }
        public void Dispose() { }
    }
}
