using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Havok.Files;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using StudioCore.Interface;
using AppScan = StudioCore.Editors.HavokEditor.HavokBehaviorScan;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.HavokBehaviorScan;

/// <summary>
/// What the Behavior Editor finds in many files: its search, the names of the files, the animations of characters, and
/// bookmarks. The behavior files are those of HavokBehaviorFiles, in binders that the tests make from the same recipe.
/// </summary>
/// <remarks>On Linux the names of files are split at "/" only, so the animation files have no "\" in their names.</remarks>
public sealed class HavokBehaviorScan : IFixtureGenerator
{
    private const string Broken = "broken";

    public string Crate => "ed-havok";

    /// <summary>A file of a binder, and the behavior file that it is.</summary>
    private sealed record Item(string Name, int Id, string From);

    /// <summary>A binder of the game or the project. One without files isn't a binder at all.</summary>
    private sealed record Recipe(string Path, Item[] Files);

    private static string Shared;

    public void Generate(Fixtures fixtures)
    {
        Shared = Path.Join(fixtures.Directory, "behavior");
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        fixtures.Json("behavior_scan/names.json", new { Parsed = Parsed().ToArray(), Formatted = Formatted().ToArray() });
        fixtures.Json("behavior_scan/animations.json", Characters().ToArray());
        foreach (var (game, type) in new[] { ("er", ProjectType.ER), ("ds3", ProjectType.DS3), ("sdt", ProjectType.SDT) })
            InFolder(folder => fixtures.Json($"behavior_scan/{game}.json", Scan(folder, game, type)));
        InFolder(folder => fixtures.Json("behavior_scan/bookmarks.json", Bookmarks(folder)));
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorScan).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        // Where the application looks for the file lists of the games
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside)) Directory.CreateSymbolicLink(beside, Path.GetFullPath("Assets"));
    }

    private static void InFolder(Action<string> work)
    {
        var folder = Directory.CreateTempSubdirectory("HavokBehaviorScan").FullName;
        try { work(folder); }
        finally { Directory.Delete(folder, true); }
    }

    private static ProjectEntry Project(string folder, ProjectType type)
    {
        foreach (var part in new[] { "game", "project" }) Directory.CreateDirectory(Path.Join(folder, part));
        var project = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = type, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game") }
        };
        project.VFS = new ProjectVFS(project);
        project.VFS.Initialize();
        project.Locator = new ProjectFileLocator(project);
        return project;
    }

    private static FileDictionaryEntry Entry(string path)
    {
        var name = Path.GetFileName(path);
        return new() { Path = path, Folder = Path.GetDirectoryName(path), Filename = name.Split('.')[0], Extension = name.Split('.')[1] };
    }

    private static void Put(string folder, string path, byte[] data)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(folder, path)));
        File.WriteAllBytes(Path.Join(folder, path), data);
    }

    private static T WaitFor<T>(Func<T> get, Func<T, bool> isReady)
    {
        for (var i = 0; i < 6000; i++)
        {
            if (get() is var value && isReady(value)) return value;
            Thread.Sleep(5);
        }
        throw new TimeoutException();
    }

    #region Names of animations
    private static IEnumerable<object> Parsed()
    {
        string[] names = ["a000_003000", "a001_012000", "A020_3", "a0_0", "a00_0200", "a999_999999", "a12_12345678", "a000_003000.hkx", "a000", "a_1", "a1_", "b000_003000", "a000-003000", " a000_003000", "a+1_2", "a1_2_3", "", null];
        foreach (var name in names)
            foreach (var size in new[] { 10_000, 1_000_000 })
                yield return new { Name = name, Size = size, Id = HavokAnimationIndex.TryParseAnimationName(name, size, out var id) ? id : (long?)null };
    }

    private static IEnumerable<object> Formatted()
    {
        foreach (var size in new[] { 10_000, 1_000_000 })
        {
            var index = Activator.CreateInstance(typeof(HavokAnimationIndex), BindingFlags.Instance | BindingFlags.NonPublic, null, ["c0000", size], null) as HavokAnimationIndex;
            foreach (var (category, id) in new (long, long)[] { (0, 0), (1, 12000), (20, 3000), (1234, 12345678), (0, -1), (-3, 20) })
                yield return new { Category = category, Id = id, Size = size, Name = index.FormatAnimationName(category, id) };
        }
    }
    #endregion

    #region Animations of characters
    private static byte[] TimeAct(TAE.TAEFormat format, params long[] ids)
    {
        var tae = new TAE { Format = format, BigEndian = format is TAE.TAEFormat.DES, ID = 1, Flags = [1, 0, 1, 2, 2, 1, 1, 1], EventBank = 1, Animations = [] };
        foreach (var id in ids) tae.Animations.Add(new TAE.Animation(id, new TAE.Animation.AnimMiniHeader.Standard(), "x.hkx"));
        return tae.Write();
    }

    private static byte[] Animations(bool isOld, params (string Name, int Id, byte[] Data)[] files)
    {
        List<BinderFile> list = [.. files.Select(f => new BinderFile(Binder.FileFlags.Flag1, f.Id, f.Name, f.Data ?? "hkx"u8.ToArray()))];
        return isOld ? new BND3 { Files = list, Version = "07D7R6" }.Write(DCXType.DCX_DFLT_10000_24_9) : new BND4 { Files = list, Version = "07D7R6" }.Write(DCXType.DCX_DFLT_10000_44_9);
    }

    /// <summary>Projects with animation binders, and what the index says about characters.</summary>
    private static IEnumerable<object> Characters()
    {
        var newer = TAE.TAEFormat.SDT;
        byte[] junk = [.. "BND4"u8, .. new byte[8]];
        yield return Character(ProjectType.ER, ["c0000", "C0000", "c1000", "c2000", "c3000", "c4000", "c5000"],
            ("/chr/c0000.anibnd.dcx", Animations(false,
                ("chr/c0000/tae/a01.tae", 5000001, TimeAct(newer, 3000, 12000)),
                // The same animations as in the time act after it, which has the lower number
                ("chr/c0000/tae/z00.tae", 10000000, TimeAct(newer, 0, 20, 700)),
                ("chr/c0000/tae/a00.tae", 5000000, TimeAct(newer, 0, 20, 3000, 2003000)),
                // The second and the third id have a category in them, which is another one than that of the file
                ("chr/c0000/tae/a20.tae", 5000020, TimeAct(newer, 3000, 1000000, 21000005)),
                ("chr/c0000/tae/a21.tae", 5000021, "TAE that is broken"u8.ToArray()),
                ("chr/c0000/tae/a22.tae", 5000022, []),
                ("chr/c0000/hkx/a000_000000.hkx", 1000000000, null), ("chr/c0000/hkx/A000_003000.HKX.dcx", 1000003000, null),
                ("chr/c0000/hkx/a000_003000_x.hkx", 1000003001, null), ("chr/c0000/hkx/skeleton.hkx", 1000003002, null),
                ("chr/c0000/marker", 9999999, null))),
            ("/chr/c0000_a00_hi.anibnd.dcx", Animations(false, ("hkx/a000_000020.hkx", 1000000020, null), ("tae/a30.tae", 5000030, TimeAct(newer, 1)))),
            ("/chr/C0000_div01.anibnd.dcx", Animations(false, ("hkx/a020_003000.hkx", 1020003000, null))),
            ("/chr/c00001.anibnd.dcx", Animations(false, ("hkx/a077_000000.hkx", 1077000000, null))),
            ("/other/c0000_x.anibnd.dcx", Animations(false, ("hkx/a088_000000.hkx", 1088000000, null))),
            // An enemy: one time act for all categories. A binder of it is damaged
            ("/chr/c1000.anibnd.dcx", Animations(false, ("c1000.tae", 3000000, TimeAct(newer, 3000, 1012000, 1012001)), ("hkx/a001_012000.hkx", 1001012000, null))),
            ("/chr/c1000_div00.anibnd.dcx", junk),
            ("/chr/c2000.anibnd.dcx", "This is no binder"u8.ToArray()),
            ("/chr/c3000_div00.anibnd.dcx", Animations(false, ("hkx/a000_000001.hkx", 1000000001, null))),
            ("/chr/c4000.anibnd.dcx", Animations(false, ("c4000.tae", 3000004, TimeAct(newer, 5)))),
            ("/chr/c4000_div00.anibnd.dcx", "This is no binder"u8.ToArray()));
        yield return Character(ProjectType.DS1R, ["c0000", "c2230"],
            ("/chr/c0000.anibnd.dcx", Animations(true,
                ("chr/c0000/a00.tae", 3000000, TimeAct(TAE.TAEFormat.DS1, 0, 200)), ("chr/c0000/a01.tae", 3000001, TimeAct(TAE.TAEFormat.DS1, 200)),
                ("chr/c0000/a00_0200.hkx", 200, null))),
            ("/chr/c2230.anibnd.dcx", Animations(true, ("chr/c2230/c2230.tae", 3000000, TimeAct(TAE.TAEFormat.DS1, 3000, 13000)))));
        // The time acts are in a binder in the binder. The number that means something for other games doesn't here
        yield return Character(ProjectType.DES, ["c0000"],
            ("/chr/c0000.anibnd.dcx", Animations(true, ("chr/c0000/a00_0000.hkx", 0, null),
                ("chr/c0000/c0000.anibnd", 1, Animations(true, ("a02.tae", 3000002, TimeAct(TAE.TAEFormat.DES, 7)), ("a03_0007.hkx", 30007, null), ("marker", 9999999, null))))));
    }

    private static object Character(ProjectType type, string[] characters, params (string Path, byte[] Data)[] files)
    {
        object answer = null;
        InFolder(folder =>
        {
            var project = Project(folder, type);
            foreach (var (path, data) in files)
            {
                Put(folder, "project" + path, data);
                project.Locator.TimeActFiles.Entries.Add(Entry(path));
            }
            answer = new
            {
                Game = (int)type,
                Files = files.ToDictionary(f => f.Path, f => Convert.ToBase64String(f.Data)),
                Characters = characters.Select(c => Describe(HavokAnimationIndex.Get(project, c))).ToArray()
            };
        });
        return answer;
    }

    private static T Hidden<T>(object of, string field) => (T)of.GetType().GetField(field, BindingFlags.Instance | BindingFlags.NonPublic).GetValue(of);

    private static object Describe(HavokAnimationIndex index)
    {
        WaitFor(() => index.IsReady, ready => ready);
        return new
        {
            index.Character,
            index.CategorySize,
            IsDamaged = index.Error != null,
            TimeActs = Hidden<Dictionary<long, string>>(index, "TimeActEntries").OrderBy(e => e.Key).Select(e => $"{e.Key} {e.Value}").ToArray(),
            Categories = Hidden<Dictionary<long, SortedSet<long>>>(index, "CategoriesByAnimationID").OrderBy(e => e.Key).Select(e => $"{e.Key} {string.Join(',', e.Value)}").ToArray(),
            Files = Hidden<HashSet<string>>(index, "AnimationFiles").Select(f => f.ToLowerInvariant()).Order(StringComparer.Ordinal).ToArray()
        };
    }
    #endregion

    #region Search
    private static (Recipe[] Game, Recipe[] Project) Recipes(string game)
    {
        string own = $"{game}.hkx", changed = $"{game}_mod.hkx", odd = $"{game}_odd.hkx";
        Item graph = new(@"N:\GR\data\Behaviors\c9997.hkx", 1, own), character = new(@"N:\GR\data\Characters\c0000.hkx", 5, own);
        return (
            [
                new("/chr/c0000.behbnd.dcx", [new(@"N:\GR\data\Behaviors\c0000.hkx", 0, own), graph, character]),
                new("/chr/c1000.behbnd.dcx", [new("Behaviors/c1000.hkx", 0, odd)]),
                new("/chr/c4000.behbnd.dcx", [new("Behaviors/c4000.hkx", 0, own)]),
                // An underscore comes after the letters
                new("/chr/c10_1.behbnd.dcx", [character]),
                new("/chr/c10a1.behbnd.dcx", [new("behaviors/other.HKX", 2, odd), new("Behaviors/readme.txt", 3, odd)])
            ],
            [
                // A changed file, one as the game's, and one that the game doesn't have
                new("/chr/c0000.behbnd.dcx", [new(@"N:\GR\data\Behaviors\c0000.hkx", 0, changed), graph, character, new("Behaviors/own.hkx", 9, odd)]),
                new("/chr/c4000.behbnd.dcx", [new("Behaviors/c4000.hkx", 0, own)]),
                new("/chr/c2000.behbnd.dcx", [new("Behaviors/c2000.hkx", 0, Broken), new("Behaviors/c2001.hkx", 1, odd)]),
                new("/chr/c3000.behbnd.dcx", [])
            ]);
    }

    private static byte[] Read(string name)
    {
        if (name != Broken) return File.ReadAllBytes(Path.Join(Shared, name));
        return File.ReadAllBytes(Path.Join(Shared, "er.hkx"))[..100];
    }

    private static byte[] Made(Recipe recipe)
    {
        if (recipe.Files.Length == 0) return "This is no binder"u8.ToArray();
        var files = recipe.Files.Select(f => new BinderFile(Binder.FileFlags.Flag1, f.Id, f.Name, Read(f.From)));
        return new BND4 { Files = [.. files], Version = "07D7R6" }.Write(DCXType.DCX_DFLT_10000_44_9);
    }

    private static object Scan(string folder, string game, ProjectType type)
    {
        var (ofGame, ofProject) = Recipes(game);
        foreach (var recipe in ofGame) Put(folder, "game" + recipe.Path, Made(recipe));
        foreach (var recipe in ofProject) Put(folder, "project" + recipe.Path, Made(recipe));
        var project = Project(folder, type);
        project.Handler = (ProjectEditorHandler)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEditorHandler));
        project.Handler.CommonData = new CommonData(project);
        if (!project.Handler.CommonData.SetupHavokMeta().Result) throw new InvalidOperationException();
        var entries = ofGame.Concat(ofProject).Select(r => r.Path).Distinct().Select(Entry).ToDictionary(e => e.Filename);
        foreach (var entry in entries.Values) project.Locator.HavokBehaviorFiles.Entries.Add(entry);

        var bank = new HavokBank(project);
        var index = new HavokBehaviorFileIndex(project, bank);
        index.EnsureStarted();
        WaitFor(() => index.IsReady, ready => ready);

        var view = (HavokEditorView)RuntimeHelpers.GetUninitializedObject(typeof(HavokEditorView));
        view.Editor = (HavokEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(HavokEditorScreen));
        view.Editor.HavokBank = bank;
        view.Project = project;
        var profile = HavokTypeUtils.GetProfile(project);
        view.PropertyCache = new HavokPropertyCache { ProfileSource = () => profile };
        view.Selection = new HavokSelection(view, project) { CategoryMode = HavokCategoryMode.Behavior, BinderFileEntry = entries["c0000"] };
        view.PropertyView = (HavokPropertyView)RuntimeHelpers.GetUninitializedObject(typeof(HavokPropertyView));

        var scans = new List<object>();
        // Each search, in the files of the project
        (string Mode, string[] Texts)[] searches =
        [
            ("Event", ["w_", "State00_WC", " AttackEnd ", "nothing"]), ("Variable", ["Move", "movetype", "e"]),
            ("Animation", ["a000_0030", "3001", "a000_003000", "a001_003000", "-1", "A000_003001"]), ("State", ["Attack300", "idle"]),
            ("Name", ["_CMSG", "clip", "Shared", "\u00e4"])
        ];
        foreach (var (mode, texts) in searches)
            foreach (var text in texts)
                foreach (var exact in new[] { false, true })
                    scans.Add(Search(project, view, HavokBehaviorScope.Modified, mode, text, exact));
        scans.Add(Search(project, view, HavokBehaviorScope.All, "State", "Attack3001", false));
        scans.Add(Search(project, view, HavokBehaviorScope.Binder, "State", "Attack3001", false));

        // The same with changes that aren't saved, in a binder that the project has as the game's
        var edited = entries["c4000"];
        const string file = "Behaviors/c4000.hkx";
        bank.PopulateBehaviorBank(edited);
        bank.LoadHavokFile(bank.BehaviorBank, edited, file, false, "", "");
        var wrapper = bank.BehaviorBank[edited][file];
        var symbols = HavokBehaviorSymbols.Build(wrapper.Root, view.PropertyCache.GetCachedHavokFields);
        var state = symbols.Objects.First(o => HavokBehaviorSymbols.GetValue(o, "m_name") as string == "Attack3001");
        state.GetType().GetField("m_name").SetValue(state, "Attack3001_Edited");
        wrapper.IsDirty = true;
        foreach (var scope in new[] { HavokBehaviorScope.Binder, HavokBehaviorScope.Modified, HavokBehaviorScope.All })
            scans.Add(Search(project, view, scope, "State", "Attack3001", false, "c4000"));
        view.Selection.BinderFileEntry = edited;
        scans.Add(Search(project, view, HavokBehaviorScope.Binder, "State", "Attack3001", false, "c4000"));

        // A selector in the place of the state machine that everything was in
        var graph = symbols.BehaviorGraphs.Single();
        graph.GetType().GetField("m_rootGenerator").SetValue(graph, symbols.Selectors.First(o => HavokBehaviorSymbols.GetValue(o, "m_name") as string == "Shared"));
        var alone = Search(project, view, HavokBehaviorScope.Binder, "Animation", "9000", false, "c4000");

        return new
        {
            Game = ofGame,
            Project = ofProject,
            Index = index.Binders.Select(b => new { Binder = b.Filename, Files = index.TryGetFiles(b, out var files) ? files : null }).ToArray(),
            index.Failed,
            Scans = scans,
            Alone = alone,
            Locators = new[] { $"{game}.hkx", $"{game}_mod.hkx", $"{game}_odd.hkx" }.ToDictionary(f => f, f => Locators(f, profile))
        };
    }

    private static object Search(ProjectEntry project, HavokEditorView view, HavokBehaviorScope scope, string mode, string text, bool exact, string unsaved = null)
    {
        foreach (var binder in project.Locator.HavokBehaviorFiles.Entries)
            WaitFor(() => project.VFS.FileStatus(binder.Path), status => status != VanillaStatus.None);

        // As HavokBehaviorSearchTool.Run, which can't run without a window
        var trimmed = text.Trim();
        bool Match(string value) => value != null && (exact ? string.Equals(value, trimmed, StringComparison.OrdinalIgnoreCase) : value.Contains(trimmed, StringComparison.OrdinalIgnoreCase));
        var method = typeof(HavokBehaviorSearchTool).GetMethod($"Search{mode}s", BindingFlags.Static | BindingFlags.NonPublic);
        HavokScanWork work = (symbols, p, sink) => method.Invoke(null, mode switch
        {
            "Event" => [symbols, p, sink, (Func<string, bool>)Match],
            "Animation" => [symbols, sink, (Func<string, bool>)Match, trimmed],
            _ => [symbols, sink, (Func<string, bool>)Match]
        });
        var scan = new AppScan();
        scan.Start(view, project, scope, work);
        WaitFor(() => scan.IsRunning, running => !running);

        // The binders are read at the same time, so their results have no order
        var results = scan.Snapshot().OrderBy(r => r.Binder.Filename == unsaved ? 0 : 1).ThenBy(r => r.Binder.Filename, StringComparer.OrdinalIgnoreCase);
        return new
        {
            Scope = scope, Mode = mode, Text = text, Exact = exact, Unsaved = unsaved, Shown = view.Selection.BinderFileEntry.Filename,
            Results = results.Select(r => $"{r.FileLabel}|{Text(r.Target)}|{r.Jump} {r.Index}|{r.Text}").ToArray(),
            Failed = scan.Failed.Order(StringComparer.OrdinalIgnoreCase).ToArray()
        };
    }

    private static string Text(HavokObjectLocator locator) => locator == null ? "-" : $"{locator.TypeName} {locator.Ordinal} {locator.Name}";

    /// <summary>Those of the objects of a file, in the order of the walk. An object that isn't in it has none.</summary>
    private static string Locators(string file, Havok.HavokProfile profile)
    {
        var symbols = Symbols(file, profile);
        var locators = new HavokLocatorIndex(symbols);
        if (locators.Get(new object()) != null) throw new InvalidOperationException();
        return string.Join("\n", Objects(symbols).Select(o =>
        {
            var locator = locators.Get(o);
            if (!ReferenceEquals(locator.Resolve(symbols), o)) throw new InvalidOperationException();
            return Text(locator);
        }));
    }

    /// <summary>Without the property bags, which can't be chosen anywhere. The port has no objects for them.</summary>
    private static IEnumerable<object> Objects(HavokBehaviorSymbols symbols) => symbols.Objects.Where(o => o.GetType().Name != "hkPropertyBag");

    private static HavokBehaviorSymbols Symbols(string file, Havok.HavokProfile profile) =>
        HavokBehaviorSymbols.Build(HavokFile.Read(Read(file), profile).Root, new HavokPropertyCache { ProfileSource = () => profile }.GetCachedHavokFields);
    #endregion

    #region Bookmarks
    private static object Bookmarks(string folder)
    {
        var project = Project(folder, ProjectType.ER);
        var path = Path.Join(folder, "project", ".smithbox", "BehaviorBookmarks.txt");
        var bookmarks = new HavokBehaviorBookmarks(project);
        var entry = Entry("/chr/c0000.behbnd.dcx");
        var files = new[] { "er.hkx", "er_odd.hkx" };
        foreach (var file in files)
        {
            var symbols = Symbols(file, Havok.HavokProfile.ER);
            var locators = new HavokLocatorIndex(symbols);
            // Every seventh object
            foreach (var obj in Objects(symbols).Where((_, i) => i % 7 == 0))
                bookmarks.Toggle(HavokBehaviorBookmarks.For(locators, entry, $@"N:\GR\{file}", obj));
        }
        var written = File.ReadAllBytes(path);
        var labels = bookmarks.Entries.Select(b => b.FileLabel).Distinct().ToArray();
        bookmarks.Toggle(bookmarks.Entries[1]);
        bookmarks.Remove(bookmarks.Entries[^1]);
        var changed = File.ReadAllBytes(path);

        string[] lines =
        [
            "c0000\tBehaviors\\a.hkx\thkbStateMachine\tRoot\t0\tRoot label", "C0000\tbehaviors\\A.hkx\thkbStateMachine\tRoot\t0\tthe same", "c0000\tBehaviors\\a.hkx\thkbStateMachine\troot\t0\tother name",
            "", "no tabs", "c1\tf\tC\tn\tx\tbad number", "c1\tf\tC\tn\t99999999999\ttoo high", "c1\tf\tC\tn\t 7 \tspaces", "c1\tf\tC\tn\t-1\tnegative", "c1\tf\tC\tn\t+2\tplus",
            "c1\tf\tC\tn\t3", "c1\tf\tC\tn\t4\t", "c1\tf\tC\tn\t5\tmore\tparts", "\t\t\t\t6\t", "c1\tf\tC\t\u00e4\u3042\t8\t\u3042"
        ];
        // A mark for the encoding, and line ends of all kinds
        byte[] odd = [.. Encoding.UTF8.GetPreamble(), .. Encoding.UTF8.GetBytes(string.Join("\r\n", lines[..5]) + "\r" + string.Join("\n", lines[5..]))];
        File.WriteAllBytes(path, odd);
        var loaded = new HavokBehaviorBookmarks(project).Entries.Select(b => $"{b.Binder}|{b.File}|{b.TypeName}|{b.Name}|{b.Ordinal}|{b.Label}").ToArray();
        return new { Files = files, Labels = labels, Written = Encoding.UTF8.GetString(written), Changed = Encoding.UTF8.GetString(changed), Odd = Convert.ToBase64String(odd), Loaded = loaded };
    }
    #endregion
}
