using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.TextEditor;
using StudioCore.Interface;
using System.ComponentModel.DataAnnotations;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ScriptTextCoreFixtures;

/// <summary>
/// The names of the FMGs of every game as a table for Rust, and small projects with made-up texts: what C# loads from them,
/// what its actions make of them, what it finds, how it compares, and the files it saves.
/// </summary>
public sealed class ScriptTextCore : IFixtureGenerator
{
    public string Crate => "ed-text";

    private static readonly CaptureLog Log = new();

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptTextCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The assets are read from beside the program, and the names in the archives from the working directory
        Environment.CurrentDirectory = data;
        AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", data + Path.DirectorySeparatorChar);
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(b => b.AddProvider(Log));
        LOC.Setup();
        LOC.Load();

        File.WriteAllText(Path.Join(root, "..", "crates", Crate, "src", "text_core", "tables.rs"), Tables.Write());
        fixtures.Json("text_core/names.json", Names());
        fixtures.Json("text_core/definitions.json", Definitions(data));
        foreach (var one in Projects.All())
            InFolder(one.Files, folder => fixtures.Json($"text_core/{one.Name}.json", Run(one, folder)));
        fixtures.Json("text_core/actions.json", InFolder(Projects.Edited.Files, Actions));
        fixtures.Json("text_core/find.json", Projects.All().Where(p => p.Roles.Length > 0).Select(p => InFolder(p.Files, folder => Find(p, folder))).ToArray());
        fixtures.Json("text_core/stored.json", Stored());
    }

    private static T InFolder<T>(IEnumerable<Source> files, Func<string, T> run)
    {
        var temp = Directory.CreateTempSubdirectory("ScriptTextCore").FullName;
        try
        {
            Reset();
            foreach (var file in files)
            {
                var path = Path.Join(temp, file.IsProject ? "project" : "game", file.Path);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, file.Data);
            }
            return run(temp);
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static void InFolder(IEnumerable<Source> files, Action<string> run) => InFolder(files, folder => { run(folder); return 0; });

    private static void Reset()
    {
        var settings = CFG.Current.TextEditor;
        var defaults = Activator.CreateInstance(settings.GetType());
        foreach (var field in settings.GetType().GetFields(BindingFlags.Public | BindingFlags.Instance))
            field.SetValue(settings, field.GetValue(defaults));
        Log.Lines.Clear();
    }

    // Names of containers and languages, by path

    private static object Names()
    {
        string[] folders = ["ENGLISH", "english", "engus", "enggb", "FRENCH", "french", "frafr", "fraus", "GERMAN", "germany", "deude", "ITALIAN", "italian", "itait",
            "JAPANESE", "japanese", "jpnjp", "KOREAN", "korean", "korkr", "POLISH", "polish", "polpl", "RUSSIAN", "russian", "rusru", "SPANISH", "spanish", "spaes",
            "neutralspanish", "NSPANISH", "spaar", "TCHINESE", "chinese", "zhotw", "SCHINESE", "zhocn", "dandk", "finfi", "nldnl", "norno", "swese", "turtr",
            "PORTUGUESE", "portuguese", "porbr", "porpt", "araae", "thath", "na_english", "as", "eu", "common", "Common", "Engus", "Lang/EN", "lang/US", "LANG/uk",
            "lang/fr", "lang/ge", "lang/it", "lang/jp", "lang/kr", "lang/es", "lang/sp", "lang/cn", "x_menu", "item"];
        string[] names = ["item", "menu", "item_dlc01", "menu_dlc01", "item_dlc02", "menu_dlc02", "item_dlc1", "menu_dlc1", "item_dlc2", "menu_dlc2", "sample",
            "ngword", "sellregion", "common", "Item", "talk_menu", "bloodmessageword"];
        var paths = folders.Select(f => $"/msg/{f}/item.msgbnd.dcx").Concat(names.Select(n => $"/msg/{n}.msgbnd.dcx")).Concat(names.Select(n => $"/msg/frafr/{n}.msgbnd.dcx"))
            .Append("\\msg\\engus\\item.msgbnd.dcx").Append("/menu/text/english/bloodmes/m10_02_00_00.fmg").Append("/menu/text/french/talk/m10_02_00_00.fmg").Append("/menu/text/english/common.fmg").ToArray();
        ProjectType[] games = Enum.GetValues<ProjectType>();
        return new
        {
            Categories = paths.Select(p => new
            {
                Path = p,
                Language = TextUtils.GetLanguageCategory(Project(ProjectType.ER, "/nowhere"), p).ToString(),
                InDemonsSouls = TextUtils.GetLanguageCategory(Project(ProjectType.DES, "/nowhere"), p).ToString(),
                Sub = TextUtils.GetSubCategory(p).ToString()
            }).ToArray(),
            Containers = games.Select(game => new
            {
                Game = game.ToString(),
                Files = names.Select(name =>
                {
                    var project = Project(game, "/nowhere");
                    var entry = new FileDictionaryEntry { Path = $"/msg/engus/{name}.msgbnd.dcx", Folder = "/msg/engus", Filename = name, Extension = "msgbnd", Archive = "data0" };
                    var container = new TextContainerWrapper(project) { FileEntry = entry };
                    string Display(bool hide)
                    {
                        CFG.Current.TextEditor.TextEditor_Container_List_Hide_Unused_Containers = hide;
                        return container.GetContainerDisplayName();
                    }
                    return new { Name = name, Short = Display(true), Long = Display(false), IsUnused = container.IsContainerUnused(), IsObsolete = TextUtils.IsObsoleteContainer(project, entry) };
                }).ToArray()
            }).ToArray(),
            FileNames = new[] { "a.json", " b.JSON ", "x<y>:z", "dots...", "", "  ", "a/b\\c", ".json", "名 前.txt", "end. ." }
                // Windows refuses more characters than this system
                .Select(n => new[] { n, SanitizeAsOnWindows(n) }).ToArray()
        };
    }

    private static string SanitizeAsOnWindows(string name) =>
        TextUtils.SanitizeFileName(string.Concat(name.Select(c => c < 32 || "\"<>|:*?\\/".Contains(c) ? '_' : c)));

    // Groups, descriptors and templates, from the program's own files and from damaged ones

    private static object Definitions(string data)
    {
        var temp = Directory.CreateTempSubdirectory("ScriptTextCore").FullName;
        var own = Directory.CreateTempSubdirectory("ScriptTextCore").FullName;
        try
        {
            // The program asks for "FMG Descriptor Registry.json", which this system doesn't take for the file that is there
            foreach (var file in Directory.GetFiles(Path.Join(data, "Assets", "FMG"), "*.json", SearchOption.AllDirectories))
            {
                var copy = Path.Join(own, Path.GetRelativePath(data, file).Replace("Fmg Descriptor", "FMG Descriptor"));
                Directory.CreateDirectory(Path.GetDirectoryName(copy));
                File.Copy(file, copy);
            }
            AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", own + Path.DirectorySeparatorChar);
            var games = Enum.GetValues<ProjectType>().Where(g => g != ProjectType.Undefined).Select(game =>
            {
                Log.Lines.Clear();
                var text = Setup(game);
                return new { Game = game.ToString(), Groups = Hash(Groups(text)), Descriptors = Hash(Descriptors(text)), Templates = Hash(Templates(text)), Count = text.EntryGroups.Groups.Count };
            }).ToArray();

            AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", temp + Path.DirectorySeparatorChar);
            var files = new Dictionary<string, string>
            {
                ["ER/Text Entry Groups.json"] = """
                    { "Groups": [
                      { "Name": "Good", "Slots": [ { "Meaning": " title ", "FmgID": 10 }, { "Meaning": "Something Else", "FmgID": 20 } ] },
                      { "Name": null, "Slots": [ { "Meaning": "Title", "FmgID": 10 }, { "Meaning": "Lore", "FmgID": 11 } ] },
                      { "Name": "Dropped", "Slots": [ { "Meaning": "Title", "FmgID": 30 }, null, { "Meaning": " ", "FmgID": 31 }, { "FmgID": 32 }, { "Meaning": "Again", "FmgID": 30 } ] },
                      { "Name": "Long", "Slots": [ { "Meaning": "A", "FmgID": 101 }, { "Meaning": "B", "FmgID": 102 }, { "Meaning": "C", "FmgID": 103 }, { "Meaning": "D", "FmgID": 104 },
                        { "Meaning": "E", "FmgID": 105 }, { "Meaning": "F", "FmgID": 106 }, { "Meaning": "G", "FmgID": 107 }, { "Meaning": "H", "FmgID": 108 }, { "Meaning": "I", "FmgID": 109 },
                        { "Meaning": "J", "FmgID": 110 }, { "Meaning": "K", "FmgID": 111 }, { "Meaning": "L", "FmgID": 112 } ] },
                      { "Name": "None", "Slots": null }, { "Name": "Empty", "Slots": [] }, null
                    ] }
                    """,
                ["NR/Text Entry Groups.json"] = "{ \"Groups\": [ { \"Name\": ",
                ["SDT/Text Entry Groups.json"] = "null",
                ["ER/FMG Descriptor Registry.json"] = """
                    { "ProjectType": 8, "Languages": [ { "Abbreviation": "engus", "Language": "English", "LanguageKey": "TEXT_Language_English" } ],
                      "Containers": [ { "FullName": "item.msgbnd.dcx", "SimpleName": "item", "ContainerName": "Item", "VariantName": "Vanilla", "DisplayName": "Item", "Obsolete": true } ],
                      "List": [ { "ID": 10, "DisplayName": "Goods", "Domain": "Goods", "Container": "Item", "Role": "Title", "Variant": "Vanilla" }, { "ID": 11 } ], "Unknown": 3 }
                    """,
                ["SDT/FMG Descriptor Registry.json"] = "[]",
                ["Templates/B.json"] = """{ "OrderID": 1, "Name": "B", "LocalizationKey": "KEY", "ApplyAsPrefix": true, "Amount": 2, "IncrementID": 100, "Entries": [ "+1", "+2" ] }""",
                ["Templates/a.json"] = """{ "OrderID": 2, "Name": "A" }""",
                ["Templates/null.json"] = "null",
                ["Templates/broken.json"] = "{",
            };
            foreach (var (name, text) in files)
            {
                var path = Path.Join(temp, "Assets", "FMG", name);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllText(path, text);
            }
            var broken = new[] { ProjectType.ER, ProjectType.NR, ProjectType.SDT, ProjectType.AC6 }.Select(game =>
            {
                Log.Lines.Clear();
                var text = Setup(game);
                return new
                {
                    Game = game.ToString(), Groups = Groups(text), Descriptors = Descriptors(text), Templates = Templates(text),
                    Log = Log.Lines.Where(l => !l.StartsWith("Information")).Select(l => l.Replace(temp, "").Replace('\\', '/')).Order(StringComparer.Ordinal).ToArray()
                };
            }).ToArray();
            return new { Games = games, Files = files, Broken = broken };
        }
        finally
        {
            AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", data + Path.DirectorySeparatorChar);
            Directory.Delete(temp, true);
            Directory.Delete(own, true);
        }
    }

    private static TextData Setup(ProjectType game)
    {
        var text = new TextData(Project(game, "/nowhere"));
        text.SetupFmgDescriptors().Wait();
        text.SetupEntryGroups().Wait();
        text.SetupIncrementalTemplates().Wait();
        return text;
    }

    private static string[] Groups(TextData text) => new TextEntryGroupManager(null, WithText(text)).GetGroupings()
        .Select(g => $"{g.Name}: {string.Join(", ", g.Slots.Select(s => $"{s.Meaning}={s.FmgID} [{s.Label}]{(s.IsTitle ? "!" : "")}"))}").ToArray();

    private static ProjectEntry WithText(TextData text)
    {
        text.Project.Handler.TextData = text;
        return text.Project;
    }

    private static string[] Descriptors(TextData text)
    {
        var all = text.FmgDescriptors;
        if (all == null)
            return ["null"];
        return [((int)all.ProjectType).ToString(),
            .. all.Languages.Select(l => $"{l.Abbreviation}|{l.Language}|{l.LanguageKey}"),
            .. all.Containers.Select(c => $"{c.FullName}|{c.SimpleName}|{c.ContainerName}|{c.VariantName}|{c.DisplayName}|{c.Obsolete}"),
            .. all.List.Select(f => $"{f.ID}|{f.DisplayName}|{f.Domain}|{f.SecondaryDomain}|{f.Container}|{f.Role}|{f.Variant}")];
    }

    // In the order of the disk otherwise
    private static string[] Templates(TextData text) => text.Templates.OrderBy(t => t.OrderID).ThenBy(t => t.Name, StringComparer.Ordinal)
        .Select(t => $"{t.OrderID}|{t.Name}|{t.LocalizationKey}|{t.ApplyAsPrefix}|{t.Amount}|{t.IncrementID}|{string.Join(",", t.Entries ?? [])}").ToArray();

    private static string Hash(IEnumerable<string> lines) => Hash(Encoding.UTF8.GetBytes(string.Join("\n", lines)));

    private static string Hash(byte[] bytes) => bytes.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    // Projects

    private static ProjectEntry Project(ProjectType game, string folder)
    {
        var project = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game") }
        };
        project.Handler = new ProjectEditorHandler(project);
        return project;
    }

    private static TextEditorView Open(ProjectType game, string folder)
    {
        var project = Project(game, folder);
        project.VFS = new ProjectVFS(project);
        Directory.CreateDirectory(project.Descriptor.ProjectPath);
        Directory.CreateDirectory(project.Descriptor.DataPath);
        project.VFS.Initialize();
        project.Locator = (ProjectFileLocator)RuntimeHelpers.GetUninitializedObject(typeof(ProjectFileLocator));
        project.Locator.TextFiles = new FileDictionary
        {
            Entries = new[] { "game", "project" }.Select(f => Path.Join(folder, f)).SelectMany(f => Directory.GetFiles(f, "*", SearchOption.AllDirectories).Select(p => Path.GetRelativePath(f, p).Replace('\\', '/')))
                .Distinct().Order(StringComparer.Ordinal).Select(p =>
                {
                    var name = Path.GetFileName(p);
                    var plain = name.EndsWith(".dcx") ? name[..^4] : name;
                    return new FileDictionaryEntry { Archive = "data0", Path = $"/{p}", Folder = $"/{Path.GetDirectoryName(p)}", Filename = Path.GetFileNameWithoutExtension(plain), Extension = Path.GetExtension(plain)[1..] };
                }).ToHashSet()
        };
        var text = new TextData(project);
        project.Handler.TextData = text;
        text.Setup().Wait();
        var view = new TextEditorView(null, project, 0);
        return view;
    }

    private static TextBank Bank(TextEditorView view) => view.Project.Handler.TextData.PrimaryBank;

    private static IEnumerable<TextContainerWrapper> Containers(TextBank bank) => bank.Containers.Values.OrderBy(c => c.FileEntry.Path, StringComparer.Ordinal);

    private static object[] Entries(IEnumerable<FMG.Entry> entries) => entries.Select(e => new object[] { e.ID, e.Text }).ToArray<object>();

    private static object Run(Project one, string folder)
    {
        CFG.Current.TextEditor.TextEditor_Primary_Category = one.Primary;
        var view = Open(one.Game, folder);
        // Without the messages about the assets, which are Definitions'
        var log = Log.Lines.Where(l => l.StartsWith("Error") && !l.Contains("Descriptor")).Order(StringComparer.Ordinal).ToArray();
        var known = Containers(Bank(view)).Select(c => new { c.FileEntry.Path, Count = c.FmgWrappers.Count }).ToArray();
        Log.Lines.Clear();
        foreach (var bank in new[] { Bank(view), view.Project.Handler.TextData.VanillaBank })
            foreach (var container in bank.Containers.Values.Where(c => c.FmgWrappers.Count == 0))
                bank.LoadFmgWrappers(container);
        var failed = Log.Lines.Where(l => l.StartsWith("Error")).Distinct().Order(StringComparer.Ordinal).ToArray();
        var loaded = Containers(Bank(view)).Select(c => Dump(view, c)).ToArray();

        foreach (var edit in one.Edits)
            view.ActionManager.ExecuteAction(Action(view, edit));
        var unsaved = Containers(Bank(view)).SelectMany(c => c.FmgWrappers.Where(f => f.IsDirty).Select(f => $"{c.FileEntry.Path}|{f.ID}")).ToArray();
        var before = Read(folder);
        var saves = new BackgroundSave();
        saves.Start(Bank(view).PrepareTextFiles());
        saves.Finish();
        if (Bank(view).Containers.Values.Any(c => c.IsDirty()))
            throw new Exception($"{one.Name} wasn't saved: {string.Join("\n", Log.Lines)}");
        return new
        {
            Game = one.Game.ToString(),
            Primary = one.Primary.ToString(),
            Files = before,
            Known = known,
            Log = log,
            Failed = failed,
            Loaded = loaded,
            one.Edits,
            Unsaved = unsaved,
            Saved = Read(folder).Where(f => !f.Key.EndsWith(".prev") && before.GetValueOrDefault(f.Key) != f.Value).ToDictionary()
        };
    }

    private static object Dump(TextEditorView view, TextContainerWrapper container)
    {
        view.Selection.SelectedContainerWrapper = container;
        var project = view.Project;
        return new
        {
            container.FileEntry.Path,
            Language = container.ContainerDisplayCategory.ToString(),
            Sub = container.ContainerDisplaySubCategory.ToString(),
            Compression = container.CompressionType.ToString(),
            Name = container.GetContainerDisplayName(),
            Fmgs = container.FmgWrappers.Select(fmg =>
            {
                view.Selection.SelectedFmgWrapper = fmg;
                view.DifferenceManager.TrackFmgDifferences();
                return new
                {
                    fmg.ID, Name = fmg.Name.Replace(Projects.Folder, ""),
                    Display = TextUtils.GetFmgDisplayName(project, container, fmg.ID, fmg.Name),
                    Internal = TextUtils.GetFmgInternalName(project, container, fmg.ID, fmg.Name),
                    Group = TextUtils.GetFmgGrouping(project, container, fmg.ID, fmg.Name),
                    Dlc = TextUtils.GetFmgDlcGrouping(project, container, fmg.ID, fmg.Name),
                    Status = view.DifferenceManager.FmgStatus(container, fmg).ToString(),
                    Deleted = Entries(view.DifferenceManager.DeletedEntries),
                    Entries = fmg.File.Entries.Select(e => new object[] { e.ID, e.Text, view.DifferenceManager.EntryStatus(e).ToString() }).ToArray()
                };
            }).ToArray()
        };
    }

    // Actions

    private static TextFmgWrapper Fmg(TextEditorView view, Edit edit) =>
        Bank(view).Containers.Values.Single(c => c.FileEntry.Path == edit.File).FmgWrappers.First(f => f.ID == edit.Fmg);

    private static EditorAction Action(TextEditorView view, Edit edit)
    {
        var fmg = Fmg(view, edit);
        var entry = edit.Index < 0 ? null : fmg.File.Entries[edit.Index];
        var container = fmg.Parent;
        switch (edit.Kind)
        {
            case "Text": return new ChangeFmgEntryText(view, container, entry, edit.Text);
            case "Sync": return new ChangeFmgEntryText(view, container, entry, edit.Text, true);
            case "Id": return new ChangeFmgEntryID(view, container, entry, edit.Id);
            case "Delete": return new DeleteFmgEntry(view, container, fmg.File, entry);
            case "Duplicate": return new DuplicateFmgEntry(view, container, fmg.File, entry, edit.Id);
            case "Sort": return new SortFmgList(fmg);
            case "Slot": return new AddAssociatedEntry(view, container, fmg.File, new FMG.Entry(fmg.File, edit.Id, edit.Text));
            case "Add":
                var added = new FMG.Entry(fmg.File, edit.Id, edit.Text);
                return new AddFmgEntry(view, container, added, added, edit.Id);
            default: throw new Exception(edit.Kind);
        }
    }

    private static object[] State(TextEditorView view, string file) => Bank(view).Containers.Values.Single(c => c.FileEntry.Path == file).FmgWrappers
        // Writing sorts the entries, so not the ones in the editor
        .Select(f => new object[] { f.ID, Entries(f.File.Entries), Hash(f.File.Clone().Write()) }).ToArray<object>();

    private static object Actions(string folder)
    {
        const string file = Projects.EditedFile;
        var cases = new List<object>();

        void Case(string name, Edit[] edits, Action<TextEditorView> run)
        {
            Reset();
            var view = Open(ProjectType.ER, folder);
            var start = State(view, file);
            run(view);
            var done = State(view, file);
            var steps = view.ActionManager.UndoCount;
            var description = view.ActionManager.CanUndo() ? TextUndoHistory.Describe(view.ActionManager.PeekUndoAction()).Replace(Projects.Folder, "") : null;
            while (view.ActionManager.CanUndo())
                view.ActionManager.UndoAction();
            var undone = State(view, file);
            while (view.ActionManager.CanRedo())
                view.ActionManager.RedoAction();
            var redone = State(view, file);
            cases.Add(new { Name = name, Edits = edits, Steps = steps, Description = description, Done = Changed(start, done), Undone = Changed(start, undone), Redone = Changed(start, redone) });
        }

        Edit Of(string kind, int fmg, int index, int id = 0, string text = null) => new(kind, file, fmg, index, id, text);

        // Each action by itself, on a list in order, one with repeated IDs and one that is out of order
        foreach (var fmg in new[] { 10, 11, 18 })
        {
            foreach (var index in new[] { 0, 3, 7 })
            {
                var edits = new List<Edit> { Of("Text", fmg, index, 0, "changed\n名"), Of("Text", fmg, index, 0, ""), Of("Text", fmg, index), Of("Sync", fmg, index, 0, "to translate"), Of("Delete", fmg, index) };
                edits.AddRange(new[] { -5, 100, 101, 105, 9999, int.MaxValue }.SelectMany(id => new[] { Of("Id", fmg, index, id), Of("Duplicate", fmg, index, id) }));
                foreach (var edit in edits)
                    Case(edit.Kind, [edit], view => view.ActionManager.ExecuteAction(Action(view, edit)));
            }
            foreach (var id in new[] { int.MinValue, 0, 101, 102, 500, int.MaxValue })
            {
                var (add, slot) = (Of("Add", fmg, -1, id, "new"), Of("Slot", fmg, -1, id, ""));
                Case("Add", [add], view => view.ActionManager.ExecuteAction(Action(view, add)));
                Case("Slot", [slot], view => view.ActionManager.ExecuteAction(Action(view, slot)));
            }
            var sort = Of("Sort", fmg, -1);
            Case("Sort", [sort], view => view.ActionManager.ExecuteAction(Action(view, sort)));
        }

        // Several one after another, each with a step of its own, and the same as one step
        var random = new Random(5);
        foreach (var isGroup in new[] { false, true })
        {
            for (var n = 0; n < 6; n++)
            {
                var edits = new List<Edit>();
                Case(isGroup ? "Group" : "Steps", null, view =>
                {
                    var group = new List<EditorAction>();
                    foreach (var fmg in new[] { 10, 11, 18, 20 })
                    {
                        for (var i = 0; i < 4; i++)
                        {
                            var count = Fmg(view, Of("", fmg, -1)).File.Entries.Count;
                            // In a group no two may be about the same entry: the second would be made for the state before the first
                            var edit = Of(new[] { "Text", "Id", "Delete", "Duplicate", "Add" }[random.Next(5)], fmg, isGroup ? i : random.Next(count), random.Next(95, 210), $"text {random.Next(100)}");
                            if (edit.Kind == "Add")
                                edit = edit with { Index = -1 };
                            edits.Add(edit);
                            if (isGroup)
                                group.Add(Action(view, edit));
                            else
                                view.ActionManager.ExecuteAction(Action(view, edit));
                        }
                    }
                    if (isGroup)
                        view.ActionManager.ExecuteAction(new FmgGroupedAction(group));
                });
                // Known only now
                var last = cases[^1];
                cases[^1] = new { Name = isGroup ? "Group" : "Steps", Edits = edits.ToArray(), Steps = Get(last, "Steps"), Description = Get(last, "Description"), Done = Get(last, "Done"), Undone = Get(last, "Undone"), Redone = Get(last, "Redone") };
            }
        }

        // What the editor does with a selection, with and without the grouped entries
        foreach (var grouped in new[] { true, false })
        {
            foreach (var (fmg, selection) in new[] { (10, new[] { 1 }), (10, [0, 1, 2]), (10, [2, 5]), (20, [0]), (11, [2]), (18, [1, 2]) })
            {
                void Select(TextEditorView view)
                {
                    CFG.Current.TextEditor.TextEditor_Text_Entry_Enable_Grouped_Entries = grouped;
                    var wrapper = Fmg(view, Of("", fmg, -1));
                    view.Selection.SelectedContainerWrapper = wrapper.Parent;
                    view.Selection.SelectFmg(wrapper);
                    view.Selection.FmgEntryMultiselect.StoredEntries.Clear();
                    foreach (var index in selection)
                        view.Selection.FmgEntryMultiselect.StoredEntries.Add(index, wrapper.File.Entries[index]);
                    (view.Selection._selectedFmgEntryIndex, view.Selection._selectedFmgEntry) = (selection[0], wrapper.File.Entries[selection[0]]);
                }
                Edit[] edits = [.. selection.Select(index => Of(grouped ? "Grouped" : "Single", fmg, index))];
                Case("DuplicateSelected", edits, view => { Select(view); view.ActionHandler.DuplicateEntries(); });
                Case("DeleteSelected", edits, view => { Select(view); view.ActionHandler.ExecuteDelete(); });
                foreach (var id in new[] { 100, 103, 4000 })
                    Case("SetId", [.. edits.Take(1).Select(e => e with { Id = id })], view =>
                    {
                        Select(view);
                        var entry = view.Selection._selectedFmgEntry;
                        var group = view.EntryGroupManager.GetEntryGroup(entry);
                        List<FMG.Entry> targets = grouped && group.SupportsGrouping ? group.Entries.Append(entry).Distinct().ToList() : [entry];
                        typeof(TextContents).GetMethod("ApplyIdChange", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(view.TextContents, [targets, id]);
                    });
            }
        }

        Reset();
        var opened = Open(ProjectType.ER, folder);
        return new { Files = Read(folder), File = file, Start = State(opened, file), Cases = cases, Groups = GroupsOf(opened, file), Views = Views(folder) };
    }

    /// <summary>
    /// Two views, each with a history, change the same few entries at random. In each line the view, the edit or an undo or
    /// redo, and the hash of what the entries are then.
    /// </summary>
    private static string[][] Views(string folder)
    {
        var random = new Random(11);
        return [.. Enumerable.Range(0, 40).Select(_ =>
        {
            Reset();
            var view = Open(ProjectType.ER, folder);
            ActionManager[] histories = [new(), new()];
            var fmgs = new[] { 10, 20 }.Select(id => Fmg(view, new("", Projects.EditedFile, id, -1, 0, null))).ToArray();
            var lines = new List<string>();
            for (var n = 0; n < 60; n++)
            {
                // At the end each takes back what it did last
                var who = n < 40 ? random.Next(2) : n / 10 % 2;
                var history = histories[who];
                var kind = n >= 40 ? "Undo" : new[] { "Text", "Id", "Delete", "Duplicate", "Add", "Undo", "Undo", "Undo", "Redo", "Redo" }[random.Next(10)];
                var fmg = fmgs[random.Next(2)];
                var entries = fmg.File.Entries;
                var index = kind == "Add" || entries.Count == 0 ? -1 : random.Next(Math.Min(entries.Count, 4));
                var edit = new Edit(kind, Projects.EditedFile, fmg.ID, index, random.Next(95, 110), $"text {n}");
                switch (kind)
                {
                    case "Undo" when history.CanUndo(): history.UndoAction(); break;
                    case "Redo" when history.CanRedo(): history.RedoAction(); break;
                    // Nothing to do, or no step in the Rust
                    case "Undo" or "Redo": continue;
                    case not "Add" when index < 0 || kind == "Id" && entries[index].ID == edit.Id: continue;
                    default: history.ExecuteAction(Action(view, edit)); break;
                }
                // The same entry is in a list twice when one view brings it back after the other did
                if (fmgs.Any(f => f.File.Entries.Distinct(ReferenceEqualityComparer.Instance).Count() < f.File.Entries.Count))
                    break;
                var now = string.Concat(fmgs.SelectMany(f => f.File.Entries.Select(e => $"{f.ID} {e.ID} {e.Text ?? "null"}\n")));
                lines.Add($"{who} {kind} {edit.Fmg} {edit.Index} {edit.Id} {n} {Hash(Encoding.UTF8.GetBytes(now))}");
            }
            return lines.ToArray();
        })];
    }

    private static object Get(object of, string name) => of.GetType().GetProperty(name).GetValue(of);

    /// <summary>Only the FMGs that aren't as before, to keep the file small.</summary>
    private static object[] Changed(object[] before, object[] after) => after.Zip(before)
        .Where(p => System.Text.Json.JsonSerializer.Serialize(p.First) != System.Text.Json.JsonSerializer.Serialize(p.Second)).Select(p => p.First).ToArray();

    private static object[] GroupsOf(TextEditorView view, string file)
    {
        var container = Bank(view).Containers.Values.Single(c => c.FileEntry.Path == file);
        view.Selection.SelectedContainerWrapper = container;
        return container.FmgWrappers.SelectMany(fmg => fmg.File.Entries.Select((entry, index) =>
        {
            view.Selection.SelectedFmgWrapper = fmg;
            var group = view.EntryGroupManager.GetEntryGroup(entry);
            return (object)new
            {
                Fmg = fmg.ID, Index = index, group.SupportsGrouping,
                Slots = group.Slots.Select(s => $"{s.Label}{(s.IsTitle ? "!" : "")} {s.Wrapper.ID} {(s.Entry == null ? -1 : s.Wrapper.File.Entries.IndexOf(s.Entry))}").ToArray()
            };
        })).ToArray();
    }

    // Finding

    private static object Find(Project one, string folder)
    {
        CFG.Current.TextEditor.TextEditor_Primary_Category = one.Primary;
        var view = Open(one.Game, folder);
        var ids = new[] { -9999, -205, -101, 0, 7, 100, 101, 105, 140, 200, 205, 300, 305, 400, 9999, int.MaxValue };
        var offsets = new[] { 0, 1, 100 };
        // Only what is found, to keep the file small
        var results = one.Roles.ToDictionary(role => role, role => ids.SelectMany(id => offsets.Select(offset =>
        {
            var result = TextFinder.GetTextResult(view, role, id, offset);
            return result == null ? null : new object[] { id, offset, $"{result.ContainerWrapper.FileEntry.Path}|{result.FmgID}|{result.Fmg.Entries.IndexOf(result.Entry)}" };
        })).Where(r => r != null).ToArray());
        return new
        {
            Project = one.Name, Ids = ids, Offsets = offsets, Results = results,
            Global = new[] { ("goods", true), ("GOODS", false), ("105", true), ("名", false), ("99999999999", true), ("zzz", true) }.Select(s => new
            {
                Term = s.Item1, IgnoreCase = s.Item2,
                Found = new[] { SearchMatchType.All, SearchMatchType.Text, SearchMatchType.ID }.Select(match =>
                    TextFinder.GetGlobalTextResult(view, s.Item1, SearchFilterType.PrimaryCategory, match, s.Item2).Select(r => $"{r.ContainerWrapper.FileEntry.Path}|{r.FmgID}|{r.Fmg.Entries.IndexOf(r.Entry)}").Order(StringComparer.Ordinal).ToArray()).ToArray()
            }).ToArray()
        };
    }

    // The JSON of exported texts

    private static object Stored()
    {
        var fmg = new FMG(FMG.FMGVersion.DarkSouls3) { Name = "WeaponName.fmg", Entries = [] };
        fmg.Entries.AddRange([new FMG.Entry(fmg, 5, "é \"quoted\" <b> 名\n\t💠 & +"), new FMG.Entry(fmg, -1, null), new FMG.Entry(fmg, 7, "")]);
        var container = new StoredFmgContainer { Name = "Export", SourceContainer = "item_dlc02", SourceCategory = "English", FmgWrappers = [new() { Name = "WeaponName.fmg", ID = 11, Fmg = fmg }] };
        return new { Text = StoredFmgJson.Serialize(container).ReplaceLineEndings("\n"), Empty = StoredFmgJson.Serialize(new()).ReplaceLineEndings("\n"), List = System.Text.Json.JsonSerializer.Serialize(new TextExportList
        {
            Entries = [new() { ContainerName = "item", FmgName = "WeaponName.fmg", EntryID = 3, EntryText = "é <名>" }]
        }) };
    }

    private static SortedDictionary<string, string> Read(string folder) => new(Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(folder, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f))), StringComparer.Ordinal);

    private sealed class CaptureLog : ILoggerProvider, ILogger
    {
        public readonly List<string> Lines = [];
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => true;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            lock (Lines)
                Lines.Add($"{level}: {format(state, error)}{(Environment.GetEnvironmentVariable("SHOW_ERRORS") == null ? "" : error)}");
        }
        public void Dispose() { }
    }
}

/// <summary>A change of an entry, by its index in the FMG at that moment.</summary>
internal sealed record Edit(string Kind, string File, int Fmg, int Index, int Id, string Text);

internal sealed record Source(string Path, bool IsProject, byte[] Data);

internal sealed record Project(string Name, ProjectType Game, Source[] Files, string[] Roles, Edit[] Edits)
{
    public TextContainerCategory Primary = TextContainerCategory.English;
}

/// <summary>Made-up texts in the containers of each game.</summary>
internal static class Projects
{
    private const DCXType Edge = DCXType.DCX_EDGE, Old = DCXType.DCX_DFLT_10000_24_9, New = DCXType.DCX_DFLT_10000_44_9, Newer = DCXType.DCX_DFLT_11000_44_9, Zstd = DCXType.DCX_ZSTD;

    /// <summary>In the names of the FMGs, which this system doesn't take apart: only the last part shows on Windows.</summary>
    public const string Folder = @"N:\GAME\data\Msg\Data_ENGLISH\";

    public const string EditedFile = "/msg/engus/item_dlc02.msgbnd.dcx";

    /// <summary>With an FMG in order, one with repeated IDs, one out of order, and the rest of a group.</summary>
    public static readonly Project Edited = new("edited", ProjectType.ER,
    [
        new(EditedFile[1..], false, Named4(Zstd, ("GoodsName.fmg", 10, List(100, 101, 102, 104, 105, 107, 200, 300, 400)), ("WeaponName.fmg", 11, List(100, 100, 101, 101, 101, 105, 200, 200, 300)),
            ("NpcName.fmg", 18, Unsorted(300, 301, 100, 105, 105, 104, 9999, 1)), ("GoodsInfo.fmg", 20, List(100, 102, 103, 200)), ("GoodsCaption.fmg", 24, List(100, 101, 102, 103, 104, 400))))
    ], [], []);

    public static IEnumerable<Project> All()
    {
        yield return Old3("des", ProjectType.DES, Edge, "msg/na_english/item.msgbnd.dcx", "msg/na_english/menu.msgbnd.dcx", "msg/item.msgbnd.dcx", "msg/sample.msgbnd.dcx");
        yield return Old3("ds1", ProjectType.DS1, DCXType.None, "msg/ENGLISH/item.msgbnd", "msg/ENGLISH/menu.msgbnd", "msg/FRENCH/item.msgbnd", "msg/JAPANESE/menu.msgbnd");
        yield return Old3("ds1r", ProjectType.DS1R, Old, "msg/ENGLISH/item.msgbnd.dcx", "msg/ENGLISH/menu.msgbnd.dcx", "msg/GERMAN/item.msgbnd.dcx", "msg/POLISH/menu.msgbnd.dcx");
        yield return Loose("ds2", ProjectType.DS2);
        yield return Loose("ds2s", ProjectType.DS2S);
        yield return New4("bb", ProjectType.BB, New, "item", "menu", "msg/enggb/item.msgbnd.dcx", "msg/na/sellregion.msgbnd.dcx");
        yield return New4("ds3", ProjectType.DS3, New, "item_dlc2", "menu_dlc2", "msg/jpnjp/item_dlc2.msgbnd.dcx", "msg/engus/ngword.msgbnd.dcx", "item_dlc1");
        yield return New4("sdt", ProjectType.SDT, Newer, "item", "menu", "msg/frafr/item.msgbnd.dcx", "msg/jp/sellregion.msgbnd.dcx");
        yield return New4("er", ProjectType.ER, Newer, "item_dlc02", "menu_dlc02", "msg/araae/item_dlc02.msgbnd.dcx", "msg/engus/ngword.msgbnd.dcx", "item_dlc01");
        yield return New4("er_french", ProjectType.ER, Zstd, "item_dlc02", "menu_dlc02", "msg/frafr/item_dlc02.msgbnd.dcx", "msg/frafr/ngword.msgbnd.dcx", "item_dlc01") with { Primary = TextContainerCategory.French, Edits = [] };
        yield return New4("ac6", ProjectType.AC6, Newer, "item", "menu", "msg/thath/item.msgbnd.dcx", "msg/engus/ngword.msgbnd.dcx");
        yield return New4("nr", ProjectType.NR, Zstd, "item_dlc01", "menu_dlc01", "msg/zhocn/item_dlc01.msgbnd.dcx", "msg/engus/ngword.msgbnd.dcx", "item");
        yield return New4("db_nt", ProjectType.DB_NT, Zstd, "item_nt", "menu_nt", "msg/deude/item_nt.msgbnd.dcx", "msg/porbr/menu_nt.msgbnd.dcx");
        yield return Damaged();
    }

    private static readonly string[] Roles = ["Title_Goods", "Title_Weapons", "Title_Characters", "Summary_Goods", "Talk_Messages", "Event", "Nothing", ""];

    private static Project New4(string name, ProjectType game, DCXType compression, string item, string menu, string other, string last, string unused = null)
    {
        (string, bool)[] places = [($"msg/engus/{item}.msgbnd.dcx", true), ($"msg/engus/{menu}.msgbnd.dcx", false), (other, false), (last, true)];
        var files = Pairs(places, (path, isProject) => Bnd4(compression, Content(game, path, 2, isProject)));
        if (unused != null)
            files.Add(new($"msg/engus/{unused}.msgbnd.dcx", false, Bnd4(compression, [(10, List(100, 140)), (11, List(140, 141)), (328, List(100, 140))])));
        return new(name, game, [.. files], Roles, Edits(game, $"/{places[0].Item1}", $"/{places[1].Item1}"));
    }

    private static Project Old3(string name, ProjectType game, DCXType compression, params string[] paths)
    {
        var files = Pairs(paths.Select((p, i) => (p, i is 0 or 3)), (path, isProject) => Bnd3(game == ProjectType.DES, compression, Content(game, path, game == ProjectType.DES ? 0 : 1, isProject)));
        return new(name, game, [.. files], Roles, Edits(game, $"/{paths[0]}", $"/{paths[1]}"));
    }

    private static Project Loose(string name, ProjectType game)
    {
        (string, bool)[] places = [("menu/text/english/itemname.fmg", true), ("menu/text/english/common.fmg", false), ("menu/text/english/bloodmes/m10_02_00_00.fmg", false),
            ("menu/text/english/talk/m10_02_00_00.fmg", true), ("menu/text/french/itemname.fmg", false), ("menu/text/neutralspanish/common.fmg", true)];
        var files = Pairs(places, (path, isProject) => List(1, isProject, path[10..12], isProject ? [100, 101, 105, 300] : [100, 101, 200, 300]).Write());
        const string file = "/menu/text/english/itemname.fmg";
        return new(name, game, [.. files], ["itemname", "common", "m10_02_00_00", "item", ""],
            [new("Text", file, -1, 1, 0, "changed 名"), new("Add", file, -1, -1, 103, "new"), new("Delete", "/menu/text/english/common.fmg", -1, 0, 0, null)]);
    }

    /// <summary>One container that isn't one, one with a broken FMG, two of other languages, an FMG that the game doesn't have.</summary>
    private static Project Damaged()
    {
        var good = Named4(Zstd, ("GoodsName.fmg", 10, List(100)), ("Unknown.fmg", 7777, List(200, 201)), ("Second.fmg", 7777, List(300)), ("notes.FMG", 20, List(5)), ("a.fmg.bak", 21, List(5)));
        var broken = List(100, 101).Write();
        broken[2] = 9;
        Source[] files =
        [
            new("msg/engus/item_dlc02.msgbnd.dcx", false, good), new("msg/engus/menu_dlc02.msgbnd.dcx", false, good[..^30]),
            new("msg/engus/ngword.msgbnd.dcx", false, Named4(New, ("GoodsName.fmg", 10, List(100)), ("Broken.fmg", 11, broken))), new("msg/engus/item.msgbnd.dcx", false, []),
            new("msg/engus/item_dlc01.msgbnd.dcx", false, Encoding.ASCII.GetBytes("this is not a container of any kind")),
            new("msg/frafr/item_dlc02.msgbnd.dcx", false, Named4(New, ("Broken.fmg", 11, broken))), new("msg/deude/item_dlc02.msgbnd.dcx", false, good[..^30]),
            new("msg/frafr/menu_dlc02.msgbnd.dcx", false, good), new("msg/engus/menu.msgbnd.dcx", false, Named4(New))
        ];
        return new("damaged", ProjectType.ER, files, [], [new("Text", EditedFile, 7777, 0, 0, "changed")]);
    }

    /// <summary>All files of the game, and other copies of some in the project.</summary>
    private static List<Source> Pairs(IEnumerable<(string Path, bool InProject)> places, Func<string, bool, byte[]> build)
    {
        var files = new List<Source>();
        foreach (var (path, inProject) in places)
        {
            files.Add(new(path, false, build(path, false)));
            if (inProject)
                files.Add(new(path, true, build(path, true)));
        }
        return files;
    }

    private static Edit[] Edits(ProjectType game, string item, string menu)
    {
        return [new("Text", item, 10, 1, 0, "changed 名\nline"), new("Text", item, 11, 0, 0, null), new("Add", item, 10, -1, 102, "new"), new("Id", item, 11, 1, 900, null),
            new("Delete", menu, 1, 0, 0, null), new("Duplicate", menu, 1, 1, 104, null)];
    }

    private static (int, FMG)[] Content(ProjectType game, string path, int version, bool isProject)
    {
        int[] ids = isProject ? [100, 101, 105, 105, 200, 300, 400] : [100, 101, 105, 105, 205, 300, 400];
        int[] fmgs = path.Contains("menu") ? [1, 33, 9000] : path.Contains("sellregion") || path.Contains("ngword") || path.Contains("sample") ? [0, 1] : [10, 11, 18, 20, 24, 8000];
        // The one the project adds, and those of the downloadable content
        var dlc = path.Contains("item") ? game switch { ProjectType.ER => new[] { 319, 419, 428 }, ProjectType.DS3 => [210, 250], ProjectType.DS1 or ProjectType.DS1R => [111, 119], ProjectType.NR => [411], _ => [] } : [];
        var language = path.Split('/')[1];
        return [.. fmgs.Concat(dlc).Concat(isProject ? [9500] : []).Select(id => (id, List(version, isProject && id != 18, $"{language} {id}", [.. ids.Select(i => id is 319 or 210 or 111 or 411 ? i + 1000 : i)])))];
    }

    public static FMG List(params int[] ids) => List(2, false, "goods", ids);

    private static FMG List(int version, bool isChanged, string name, int[] ids)
    {
        var fmg = new FMG((FMG.FMGVersion)version);
        foreach (var id in ids)
        {
            var count = fmg.Entries.Count;
            var text = id switch { 101 => null, 300 => "", 400 => isChanged ? null : "gone", _ => $"{name} {id} {(id == 105 ? $"é名💠 {count}" : "")}" };
            fmg.Entries.Add(new FMG.Entry(fmg, id, isChanged && id is 100 or 300 ? $"{text} by the project" : text));
        }
        return fmg;
    }

    /// <summary>In this order in the file, which FMG.Write never makes.</summary>
    private static byte[] Unsorted(params int[] ids)
    {
        var entries = List(ids).Entries;
        var starts = Enumerable.Range(0, ids.Length).Where(i => i == 0 || ids[i] != ids[i - 1] + 1).ToList();
        using var stream = new MemoryStream();
        using var writer = new BinaryWriter(stream, Encoding.Unicode);
        writer.Write([0, 0, 2, 0]);
        writer.Write(0);
        writer.Write([1, 0, 0, 0]);
        writer.Write(starts.Count);
        writer.Write(ids.Length);
        writer.Write(0xFF);
        var offsets = 40 + starts.Count * 16;
        writer.Write((long)offsets);
        writer.Write(0L);
        for (var i = 0; i < starts.Count; i++)
        {
            writer.Write(starts[i]);
            writer.Write(ids[starts[i]]);
            writer.Write(ids[(i + 1 < starts.Count ? starts[i + 1] : ids.Length) - 1]);
            writer.Write(0);
        }
        var place = (long)offsets + ids.Length * 8;
        foreach (var entry in entries)
        {
            writer.Write(entry.Text == null ? 0L : place);
            place += entry.Text == null ? 0 : (entry.Text.Length + 1) * 2;
        }
        foreach (var entry in entries.Where(e => e.Text != null))
            writer.Write(Encoding.Unicode.GetBytes(entry.Text + "\0"));
        writer.Flush();
        stream.Position = 4;
        writer.Write((int)stream.Length);
        return stream.ToArray();
    }

    private static byte[] Bnd4(DCXType compression, params (int Id, FMG Fmg)[] fmgs) => Named4(compression, [.. fmgs.Select(f => ($"Fmg_{f.Id}.fmg", f.Id, (object)f.Fmg))]);

    private static byte[] Named4(DCXType compression, params (string Name, int Id, object Fmg)[] fmgs) =>
        new BND4 { Files = Files(fmgs), Version = "11001000" }.Write(compression);

    private static byte[] Bnd3(bool isBigEndian, DCXType compression, params (int Id, FMG Fmg)[] fmgs)
    {
        var binder = new BND3 { Files = Files([.. fmgs.Select(f => ($"Fmg_{f.Id}.fmg", f.Id, (object)f.Fmg))]), Version = "07D7R6" };
        if (isBigEndian)
            (binder.BigEndian, binder.BitBigEndian) = (true, true);
        return binder.Write(compression);
    }

    /// <summary>With a file that isn't an FMG in between.</summary>
    private static List<BinderFile> Files((string Name, int Id, object Fmg)[] fmgs)
    {
        var files = fmgs.Select(f => new BinderFile(Binder.FileFlags.Flag1, f.Id, Folder + f.Name, f.Fmg is FMG fmg ? fmg.Write() : (byte[])f.Fmg)).ToList();
        files.Insert(Math.Min(1, files.Count), new BinderFile(Binder.FileFlags.Flag1, 5555, @"N:\GAME\data\other.bin", Encoding.ASCII.GetBytes("not an FMG")));
        return files;
    }
}

/// <summary>`tables.rs`, from the enums of TextCategorization.cs, which FmgIdTables.cs picks, and CategoryGroupings.cs.</summary>
internal static class Tables
{
    public static string Write()
    {
        var games = (System.Collections.IDictionary)typeof(FmgIdTables).GetField("Games", BindingFlags.NonPublic | BindingFlags.Static).GetValue(null);
        var enums = new List<Type>();
        var text = new StringBuilder("// Written by tauri/parity-app/Generators/ScriptTextCore.cs, from TextCategorization.cs, FmgIdTables.cs, CategoryGroupings.cs and\n"
            + "// TextContainerCategory.cs. Don't edit it.\n\nuse sb_contract::ProjectType;\n\nuse super::names::{GameTables, Kind, Name, Table};\n\n");

        text.Append("/// The member of `TextContainerCategory` with each number, and the localization key of its name.\npub(super) const LANGUAGES: &[(&str, &str)] = &[\n");
        foreach (var category in Enum.GetValues<TextContainerCategory>())
            text.Append($"    ({Text(category.ToString())}, {Text(Shown(category, a => a.Name))}),\n");
        text.Append("];\n\npub(super) fn languages(game: ProjectType) -> &'static [i32] {\n    match game {\n");
        foreach (var game in Enum.GetValues<ProjectType>().Where(g => g != ProjectType.Undefined))
        {
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
            text.Append($"        ProjectType::{game} => &[{string.Join(", ", TextUtils.GetSupportedLanguages(project).Select(c => (int)c))}],\n");
        }
        text.Append("        ProjectType::Undefined => &[],\n    }\n}\n\npub(super) const GAMES: &[(ProjectType, GameTables)] = &[\n");
        foreach (System.Collections.DictionaryEntry entry in games)
        {
            var name = (string)entry.Value.GetType().GetProperty("LogName").GetValue(entry.Value);
            var tables = ((FmgContainerKind Kind, Type Enum)[])entry.Value.GetType().GetProperty("Tables").GetValue(entry.Value);
            enums.AddRange(tables.Select(t => t.Enum).Except(enums));
            text.Append($"    (ProjectType::{entry.Key}, GameTables {{ log_name: {Text(name)}, tables: &[{string.Join(", ", tables.Select(t => $"(Kind::{t.Kind}, &{Constant(t.Enum)})"))}] }}),\n");
        }
        text.Append("];\n");
        foreach (var type in enums)
        {
            text.Append($"\nstatic {Constant(type)}: Table = Table {{\n    name: {Text(type.Name)},\n    names: &[\n");
            foreach (var value in Enum.GetValues(type).Cast<Enum>().Distinct().OrderBy(Convert.ToInt32))
                text.Append($"        Name {{ id: {Convert.ToInt32(value)}, internal: {Text(value.ToString())}, display: {Text(Shown(value, a => a.Name))}, group: {Text(Shown(value, a => a.ShortName))}, dlc: {Text(Shown(value, a => a.Description))} }},\n");
            text.Append("    ],\n};\n");
        }
        return text.ToString();
    }

    private static string Constant(Type type) => type.Name.Replace("_MsgBndID", "").ToUpperInvariant();

    private static string Text(string text) => System.Text.Json.JsonSerializer.Serialize(text);

    private static string Shown(Enum value, Func<DisplayAttribute, string> read) => read(value.GetType().GetField(value.ToString()).GetCustomAttribute<DisplayAttribute>());
}
