using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.EsdEditor;
using StudioCore.Interface;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.RegularExpressions;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.EsdCoreBankFixtures;

/// <summary>
/// Small projects with ESD files: what the ESD Editor lists and reads, and what is there after each of a few edits and saves.
/// A case is one file, with the contents in Base64. The list of the files that each game has is in lists.json, as a digest.
/// </summary>
public sealed class EsdCoreBank : IFixtureGenerator
{
    public string Crate => "ed-esd";

    private const DCXType Dcx = DCXType.DCX_DFLT_10000_44_9;
    private const string Talk = "script/talk/";

    private sealed record Case(string Name, ProjectType Game, (string Path, byte[] Data)[] InGame, (string Path, byte[] Data)[] InProject, string[] Steps);

    ///------------------------------------------------------------
    /// The files

    private static ESD.CommandCall Command(int id, params byte[][] arguments) => new(1, id, arguments);

    /// <summary>Three machines, with a transition that two states share and one inside another</summary>
    private static ESD NewEsd(string name, int seed, bool isLong)
    {
        var esd = new ESD(isLong, isLong ? 3 : 1) { Name = name, Unk70 = seed };
        var shared = new ESD.Condition(1, [0x41, 0xA1]) { PassCommands = { Command(seed + 4) } };
        ESD.State State(int id) => new()
        {
            EntryCommands = { Command(id, [0x40, 0xA1], [0x41, 0xA1]), Command(id + 1) },
            ExitCommands = { Command(id + 2) },
            Conditions = { new ESD.Condition { Evaluator = [0x42, 0xA1], Subconditions = { new(0, [0x43, 0xA1]) { PassCommands = { Command(id + 3) } }, new(1, [0x44, 0xA1]) } }, shared }
        };
        esd.StateGroups[1] = new() { [1] = State(seed), [0] = State(seed + 10), [12] = new() };
        // Demon's Souls has none
        if (isLong)
            esd.StateGroups[1][12].WhileCommands.Add(Command(seed + 5));
        esd.StateGroups[EsdLayout.SubMachineTop - 1] = new() { [0] = State(seed + 20), [1] = new() };
        esd.StateGroups[EsdLayout.SubMachineTop] = new() { [0] = new() };
        return esd;
    }

    private static byte[] Bnd(bool isBnd4, DCXType compression, string folder, params (string Name, byte[] Data)[] entries)
    {
        // Another file in the middle, which has to stay. With a / before the names, since C# takes no other separator on Linux
        var files = entries.Select((e, i) => new BinderFile(Binder.FileFlags.Flag1, 100 + i, $@"N:\GAME\data\{folder}\/{e.Name}", e.Data)).ToList();
        files.Insert(1, new BinderFile(Binder.FileFlags.Flag1, 7, $@"N:\GAME\data\{folder}\/info.txt", Encoding.ASCII.GetBytes("not an ESD")));
        return isBnd4 ? new BND4 { Files = files, Version = "07D7R6" }.Write(compression) : new BND3 { Files = files, Version = "07D7R6" }.Write(compression);
    }

    private static (string, byte[]) Entry(string name, int seed, bool isLong = true) => ($"{name}.esd", NewEsd(name, seed, isLong).Write());

    private static byte[] Dlse(string name, int seed, DCXType compression = DCXType.None) => EsdDlseConvert.FromEsd(NewDlse(name, seed), null).Write(compression);

    private static ESD NewDlse(string name, int seed)
    {
        var esd = NewEsd(name, seed, false);
        // Demon's Souls has no sub-machines
        esd.StateGroups.Remove(EsdLayout.SubMachineTop);
        return esd;
    }

    private static byte[] Resource(string crate, string file) => File.ReadAllBytes(Path.Join(Root(), "..", "crates", crate, "tests", "fixtures", file));

    private static string Root() => typeof(EsdCoreBank).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;

    private static byte[] Text(string text) => Encoding.UTF8.GetBytes(text);

    private static byte[] Talks(int seed, string map, params string[] names) => Bnd(true, Dcx, $@"script\talk\{map}", names.Select((n, i) => Entry(n, seed + i * 100)).ToArray());

    private static IEnumerable<Case> Cases()
    {
        const string m30 = "m30_00_00_00", comments = ".smithbox/Project/ESD/Comments/";
        var broken = new BinderFile(Binder.FileFlags.Flag1, 102, $@"N:\GAME\data\script\talk\{m30}\/t300030.esd", Text("fSSL but no ESD"));
        var withBroken = BND4.Read(Talks(1000, m30, "t300010", "t300020"));
        withBroken.Files.Add(broken);

        // An anchor for each kind of block, some that lead nowhere, and an ESD and a machine that aren't there
        const string known = """
            {
              "t300010": { "1": { "0": "a state", "0/entry/1": "a command", "0/exit/0": "", "0/c0": "a transition", "0/c0/c1": "in it", "1/c0/c0/p0": "its command", "1/c1": "shared", "0/c9": "lost", "x": "lost too", "0/c0/p5": "no such command", "0/entry/0/1": "too long", "0/c0/c0/p0/c0": "too", "12/while/0": "while", "1": " ", "\uFFFD": "after the next", "😀": "in UTF-16", "12 ": "spaces" },
                "2147483647": { "0": "x0" }, "01": { "0": "written in another way" }, "77": { "5": "no machine", "2": "in this order" } },
              "t300030": { "1": { "b": "kept", "a": null }, "3": null },
              "t300020": null,
              "gone": { "1": { "0": "dropped" } }
            }
            """;

        yield return new("binders", ProjectType.DS3,
            [($"{Talk}{m30}.talkesdbnd.dcx", withBroken.Write(Dcx)), ($"{Talk}m31_00_00_00.talkesdbnd.dcx", Talks(2000, "m31_00_00_00", "t310010")),
                ($"{Talk}m32_00_00_00.talkesdbnd.dcx", Text("no binder"))],
            [("menu/menu.menuesdbnd.dcx", Bnd(false, DCXType.DCX_DFLT_10000_24_9, "menu", Entry("menu_a", 3000), Entry("Menu_B", 3100))),
                ($"{Talk}m31_00_00_00.talkesdbnd.dcx", Talks(4000, "m31_00_00_00", "t310010", "t310020")), ($"{Talk}m99_00_00_00.talkesdbnd.dcx", Talks(5000, "m99_00_00_00", "t990010")),
                ($"{comments}{m30}.talkesdbnd.json", Text(known)), ($"{comments}m31_00_00_00.talkesdbnd.json", Text("{ damaged"))],
            [
                "open m30_00_00_00.talkesdbnd", "open m32_00_00_00.talkesdbnd", "open menu.menuesdbnd",
                "header m30_00_00_00.talkesdbnd t300010 5", "undo", "redo",
                // Moves the comments of the blocks behind it
                "removeEntry m30_00_00_00.talkesdbnd t300010 1 0 0", "comment m30_00_00_00.talkesdbnd t300010 1 0/c1 new", "comment m30_00_00_00.talkesdbnd t300020 1 12 end ", "save",
                "undo", "comment m30_00_00_00.talkesdbnd t300020 1 12 ", "save", "header menu.menuesdbnd Menu_B 6", "save",
                "comment menu.menuesdbnd menu_a 1 0 written at once", "comment menu.menuesdbnd Menu_B 1 0 of the second", "comment menu.menuesdbnd Menu_B 1 0 ", "comment menu.menuesdbnd menu_a 1 0 ",
            ]);

        yield return new("files", ProjectType.DS3,
            [($"{Talk}{m30}.talkesdbnd.dcx", withBroken.Write(Dcx))], [("menu/menu.menuesdbnd.dcx", Bnd(true, Dcx, "menu", Entry("menu_a", 3000), Entry("menu_c", 3100))),
                ("menu/names.menuesdbnd.dcx", Bnd(true, Dcx, "menu", ("Menu.D.esd", NewEsd("menu.d", 3200, true).Write()), ("menu_e.esd", NewEsd("else", 3300, true).Write()))), ($"{comments}names.menuesdbnd.json", Text("null"))],
            [
                "open m30_00_00_00.talkesdbnd", "open menu.menuesdbnd",
                "duplicateFile m30_00_00_00.talkesdbnd t300010 t300020", "duplicateFile m30_00_00_00.talkesdbnd t300010 talk", "duplicateFile m30_00_00_00.talkesdbnd t300030 t300040",
                "duplicateFile m30_00_00_00.talkesdbnd t300010 t300015", "undo", "redo", "blankFile m30_00_00_00.talkesdbnd t300099", "save",
                "renameFile m30_00_00_00.talkesdbnd t300015 t300015", "renameFile m30_00_00_00.talkesdbnd t300015 T300015", "renameFile m30_00_00_00.talkesdbnd t300015 t300010",
                "renameFile m30_00_00_00.talkesdbnd t300015 t300016", "deleteFile m30_00_00_00.talkesdbnd t300030", "save", "undo", "undo", "save",
                "renameFile menu.menuesdbnd menu_a menu_b", "deleteFile menu.menuesdbnd menu_c", "deleteFile menu.menuesdbnd menu_b", "blankFile menu.menuesdbnd MENU_B", "blankFile menu.menuesdbnd menu-d", "save",
                "open names.menuesdbnd", "renameFile names.menuesdbnd Menu.D menu_d", "renameFile names.menuesdbnd menu_e menu_f", "comment names.menuesdbnd menu_f 1 0 the first", "save",
            ]);

        yield return new("containers", ProjectType.DS3,
            [($"{Talk}{m30}.talkesdbnd.dcx", Talks(1000, m30, "t300010")), ($"{Talk}m31_00_00_00.talkesdbnd.dcx", Talks(2000, "m31_00_00_00", "t310010")), ("chr/c0000.esd.dcx", NewEsd("c0000", 6000, true).Write(Dcx))],
            [($"{Talk}m31_00_00_00.talkesdbnd.dcx", Talks(4000, "m31_00_00_00", "t310010", "t310020")), ($"{Talk}m99_00_00_00.talkesdbnd.dcx", Talks(5000, "m99_00_00_00", "t990010")),
                // Of a container that was there before
                ($"{comments}m97_00_00_00.talkesdbnd.json", Text("""{ "t970000": { "1": { "0": "left", "0/entry/0": "lost" } } }"""))],
            [
                "suggest m30_00_00_00.talkesdbnd", "suggest m99_00_00_00.talkesdbnd", "suggest c0000",
                "duplicate m30_00_00_00.talkesdbnd m31_00_00_00", "duplicate m30_00_00_00.talkesdbnd map", "duplicate m30_00_00_00.talkesdbnd m98_00_00_00", "undo", "redo",
                "new m30_00_00_00.talkesdbnd m97_00_00_00 menu", "new m30_00_00_00.talkesdbnd m97_00_00_00 t970000", "new c0000 x t1", "duplicate c0000 c0001", "save",
                "delete m30_00_00_00.talkesdbnd", "blankFile m31_00_00_00.talkesdbnd t1", "open m31_00_00_00.talkesdbnd", "delete m31_00_00_00.talkesdbnd", "delete m31_00_00_00.talkesdbnd", "delete m99_00_00_00.talkesdbnd", "undo", "redo",
                "duplicate m30_00_00_00.talkesdbnd m99_00_00_00", "save", "open m31_00_00_00.talkesdbnd",
                "duplicate m31_00_00_00.talkesdbnd m31_00_00_01", "delete m31_00_00_01.talkesdbnd", "undo", "delete c0001", "save",
                "open m97_00_00_00.talkesdbnd", "header m97_00_00_00.talkesdbnd t970000 3", "comment m97_00_00_00.talkesdbnd t970000 1 1 new", "save",
            ]);

        byte[] talks(DCXType compression) => Bnd(false, compression, "talk", ("t020010.esd", Dlse("t020010", 10)), ("t020020.esd", Dlse("t020020", 500)));
        // Two of these aren't files that the game loads
        yield return new("des", ProjectType.DES,
            [($"{Talk}m02.talkesdbnd.dcx", talks(DCXType.DCX_EDGE)), ($"{Talk}m02.talkesdbnd", talks(DCXType.None)),
                ("chr/c0000/c0000.esd.dcx", Dlse("c0000", 700, DCXType.DCX_EDGE)), ("menu/frontend.esd", Text("<?xml version=\"1.0\"?>")), ($"{Talk}t0002.esd", [.. "DLSE\0\x02\0\x01"u8, .. new byte[8]]), ($"{Talk}t0001.esd", Dlse("t0001", 900))], [("menu/title.esd", Dlse("title", 950))],
            [
                "open m02.talkesdbnd", "open c0000", "open t0001", "bank m02.talkesdbnd t020010 1 0 0 6", "header m02.talkesdbnd t020010 3", "argument m02.talkesdbnd t020010 1 0 0 50A1",
                "argument c0000 c0000 1 0 0 51A1", "argument t0001 t0001 1 0 0 52A1", "duplicate c0000 c0001", "duplicate title frontend", "duplicateFile m02.talkesdbnd t020020 t020030", "blankFile m02.talkesdbnd t020040", "save",
                "undo", "undo", "save",
            ]);

        // The names are those of the machines 1000 and 1001. That of 1010 is only in the aliases that come with Smithbox
        var edd = Resource("sb-scripts", "edd/v1_long.bin");
        var named = NewEsd("event", 100, true);
        named.StateGroups[1000] = named.StateGroups[1];
        named.StateGroups[1001] = named.StateGroups[EsdLayout.SubMachineTop];
        named.StateGroups[1010] = new() { [0] = new() };
        // The last sub-machine, and the ID before it
        named.StateGroups[EsdLayout.SubMachineTop - EsdLayout.SubMachineRange + 1] = named.StateGroups[EsdLayout.SubMachineTop - EsdLayout.SubMachineRange] = new() { [0] = new() };
        yield return new("names", ProjectType.DS2S,
            [("ezstate/event_m10_02_00_00.esd", named.Write()), ("ezstate/event_m10_02_00_00.edd", edd), ("ezstate/ai100000.esd", Text("no ESD"))],
            [("ezstate/ß.esd", Text("no ESD")), ("ezstate/old.esd", Dlse("old", 600)), ("ezstate/ai100000.edd", Text("no EDD")), ("ezstate/talk_x.esd", NewEsd("talk", 200, true).Write()), ("ezstate/other.esd", NewEsd(null, 300, true).Write()),
                ("ezstate/talk_X.esd.dcx", NewEsd("talk", 400, true).Write(DCXType.DCX_DFLT_10000_24_9)), ("ezstate/_under.esd", NewEsd("under", 500, true).Write()),
                (".smithbox/Assets/Aliases/EsdFiles.json", Text("""[{"ID":"TALK_x","Name":"A talk"},{"ID":"other","Name":""}]""")),
                (".smithbox/Assets/Aliases/EsdMachines.json", Text("""[{"ID":"event_m10_02_00_00:1000","Name":"Mine"},{"ID":"other:2147483646","Name":"Sub"},{"ID":"other:1","Name":"One","Description":"no original"},{"ID":"other:2","Name":"Two","Tags":["edd"]}]""")),
                ($"{comments}event_m10_02_00_00.json", Text("""{ "event_m10_02_00_00": { "2147483647": { "0": "x0" }, "1000": { "0": "first" } } }"""))],
            ["open event_m10_02_00_00", "open ai100000", "open talk_X", "open other", "open _under", "open old", "header other other 9", "header talk_X talk_X 9", "duplicate other another", "argument old old 1 0 0 53A1", "comment event_m10_02_00_00 event_m10_02_00_00 1010 0 text",
                "suggest event_m10_02_00_00", "duplicate talk_X talk_y", "duplicateFile other other other_2", "blankFile other other_2", "save"]);
    }

    ///------------------------------------------------------------
    /// Running them

    private readonly List<string> Messages = [];

    public void Generate(Fixtures fixtures)
    {
        // The rest is beside the program
        var data = Path.GetFullPath(Path.Join(Root(), "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        CFG.Current = new CFG();
        CFG.Current.Project.Project_Enable_Backup_Saves = false;
        CFG.Current.Project.Project_Enable_Comprehensive_Backups = false;
        // These files are too small for what the game reads
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(b => b.AddProvider(new Told(Messages)));
        LOC.Setup();
        LOC.Load();

        fixtures.Json("esd_core/bank/lists.json", Enum.GetValues<ProjectType>().Where(g => g != ProjectType.Undefined).ToDictionary(g => g.ToString(), g => InTemp(temp => Digest(Open(g, temp).Bank.Containers))));
        foreach (var one in Cases())
            fixtures.Json($"esd_core/bank/{one.Name}.json", InTemp(temp => Run(one, temp)));
    }

    private static T InTemp<T>(Func<string, T> run)
    {
        var temp = Directory.CreateTempSubdirectory("EsdCoreBank").FullName;
        try
        {
            Directory.CreateDirectory(Path.Join(temp, "game"));
            Directory.CreateDirectory(Path.Join(temp, "project"));
            return run(temp);
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static (ProjectEntry Project, EsdBank Bank) Open(ProjectType game, string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        var data = new ProjectData(entry);
        data.SetupAliases().Wait();
        entry.Handler = new ProjectEditorHandler(entry) { ProjectData = data };
        entry.Handler.EsdData = new EsdData(entry);
        if (!entry.Handler.EsdData.Setup().Result)
            throw new Exception("No list");
        return (entry, entry.Handler.EsdData.PrimaryBank);
    }

    /// <summary>Equal names are in the order the disk gives them, so that isn't compared</summary>
    private static string Digest(List<EsdContainer> containers) => Digest(containers.Select(c => $"{c.Kind}|{c.Name.ToLowerInvariant()}")) + " "
        + Digest(containers.Select(c => $"{c.Path}|{c.Name}|{c.IsBinder}|{c.EddPath}").Order(StringComparer.Ordinal));

    private static string Digest(IEnumerable<string> lines)
    {
        var all = lines.ToList();
        return $"{all.Count} {Hash(Encoding.UTF8.GetBytes(string.Concat(all.Select(l => l + "\n"))))}";
    }

    private static string Hash(byte[] data) => data.Aggregate(0xcbf29ce484222325UL, (hash, b) => unchecked((hash ^ b) * 0x100000001b3UL)).ToString("x16");

    private object Run(Case one, string temp)
    {
        foreach (var (folder, files) in new[] { ("game", one.InGame), ("project", one.InProject) })
            foreach (var (path, data) in files)
            {
                var file = Path.Join(temp, folder, path);
                Directory.CreateDirectory(Path.GetDirectoryName(file));
                File.WriteAllBytes(file, data);
            }
        var inputs = Read(temp);
        var world = new World(Open(one.Game, temp), Messages);
        var steps = new List<object>();
        var before = inputs;
        string[] list = [];
        foreach (var step in one.Steps)
        {
            Messages.Clear();
            var answer = world.Do(step.Split(' '));
            var now = Read(temp);
            var newList = world.List();
            steps.Add(new
            {
                Step = step,
                Answer = answer,
                Messages = Messages.ToArray(),
                // Null when it is as after the last step
                List = newList.SequenceEqual(list) ? null : newList,
                Unsaved = world.Bank.GetDirtyFiles(),
                Written = now.Where(f => before.GetValueOrDefault(f.Key) != f.Value).ToDictionary(),
                Gone = before.Keys.Except(now.Keys).ToArray()
            });
            (before, list) = (now, newList);
        }
        return new { Game = one.Game.ToString(), Files = inputs, Steps = steps };
    }

    /// <summary>With TIME in the place of the time in names</summary>
    private static Dictionary<string, string> Read(string folder) => Directory.GetFiles(folder, "*", SearchOption.AllDirectories).Order(StringComparer.Ordinal)
        .ToDictionary(f => Regex.Replace(Path.GetRelativePath(folder, f).Replace('\\', '/'), @"\d{4}-\d\d-\d\d_\d\d-\d\d-\d\d|_\d{8}_\d{6}", "TIME"), f => Convert.ToBase64String(File.ReadAllBytes(f)));

    private sealed class World
    {
        public readonly EsdBank Bank;
        private readonly EsdEditorView View = (EsdEditorView)RuntimeHelpers.GetUninitializedObject(typeof(EsdEditorView));
        private readonly EsdEditCommands Commands;
        private readonly EsdData Data;
        private readonly HashSet<EsdContainer> NoFile;
        private readonly List<string> Messages;

        public World((ProjectEntry Project, EsdBank Bank) opened, List<string> messages)
        {
            Bank = opened.Bank;
            Messages = messages;
            Data = opened.Project.Handler.EsdData;
            View.Project = opened.Project;
            View.ActionManager = new();
            View.Selection = new(View);
            Commands = new(View);
            NoFile = Bank.Containers.Where(c => !opened.Project.VFS.FS.FileExists(c.Path)).ToHashSet();
        }

        /// <summary>The containers that have a file, or had one or will</summary>
        public string[] List() => Bank.Containers.Where(c => !NoFile.Contains(c)).Select(c =>
        {
            var flags = $"{(c.IsNew ? "new " : "")}{(c.InProject ? "project " : "")}{(c.InGame ? "game " : "")}{(c.PendingRevert ? "reverting " : "")}{(c.IsDirty ? "unsaved " : "")}{(c.IsLoaded ? "read " : "")}{(c.LoadError != null ? "failed " : "")}";
            return $"{c.Kind} {c.Name} {c.Path} {flags}: {string.Join(" ", c.Files.Select(f => f.Name))}";
        }).ToArray();

        private static Dictionary<long, ESD.State> Machine(EsdFileWrapper file, string id) => file.Esd.StateGroups[long.Parse(id)];

        private void Run(EsdFileWrapper file, IEsdOp op) => Commands.RunNow(new EsdEditAction(file.Container, op, "test") { File = file });

        /// <summary>What the menus do at the end of a frame</summary>
        private void Flush()
        {
            var pending = (List<EsdEditAction>)typeof(EsdEditCommands).GetField("Pending", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(Commands);
            foreach (var edit in pending)
                Commands.RunNow(edit);
            pending.Clear();
        }

        public object Do(string[] step)
        {
            var container = step.Length > 1 ? Bank.FindContainer(step[1]) : null;
            var file = step.Length > 2 ? container?.Files.FirstOrDefault(f => f.Name == step[2]) : null;
            switch (step[0])
            {
                case "open":
                    container.EnsureLoaded();
                    return new { Alias = Data.Aliases.ContainerAlias(container), Error = container.LoadError, Files = container.Files.Select(Describe).ToArray() };
                case "header":
                    var value = int.Parse(step[3]);
                    if (file.IsDlse)
                        // DLSE has no room for it, so the file is written as it was
                        Run(file, new EsdSetOp<string>(() => file.Esd.Name, v => file.Esd.Name = v, step[3]));
                    else
                        Run(file, new EsdSetOp<int>(() => file.Esd.Unk70, v => file.Esd.Unk70 = v, value));
                    return null;
                case "removeEntry":
                    Run(file, new EsdRemoveOp<ESD.CommandCall>(Machine(file, step[3])[long.Parse(step[4])].EntryCommands, int.Parse(step[5])));
                    return null;
                case "bank" or "argument":
                    var command = Machine(file, step[3])[long.Parse(step[4])].EntryCommands[int.Parse(step[5])];
                    if (step[0] == "bank")
                        Run(file, new EsdSetOp<int>(() => command.CommandBank, v => command.CommandBank = v, int.Parse(step[6])));
                    else
                        Run(file, new EsdSetOp<byte[]>(() => command.Arguments[0], v => command.Arguments[0] = v, Convert.FromHexString(step[6])));
                    return null;
                case "comment":
                    // Before looking for the block, as the state view does
                    Data.Comments.EnsureLoaded(file);
                    var resolve = typeof(EsdComments).GetMethod("Resolve", BindingFlags.NonPublic | BindingFlags.Static);
                    Data.Comments.Set(file, resolve.Invoke(null, [Machine(file, step[3]), step[4]]), string.Join(" ", step.Skip(5)));
                    return null;
                case "duplicateFile":
                    Commands.DuplicateFile(file, step[3]);
                    break;
                case "renameFile":
                    Commands.RenameFile(file, step[3]);
                    break;
                case "deleteFile":
                    Commands.DeleteFile(file);
                    break;
                case "blankFile":
                    Commands.AddBlankFile(container, step[2]);
                    break;
                case "duplicate":
                    Commands.DuplicateContainer(container, step[2]);
                    break;
                case "new":
                    Commands.NewBinder(container, step[2], step[3]);
                    break;
                case "delete":
                    Commands.DeleteContainer(container);
                    break;
                case "suggest":
                    return Commands.SuggestContainerStem(container);
                case "undo":
                    View.ActionManager.UndoAction();
                    return null;
                case "redo":
                    View.ActionManager.RedoAction();
                    return null;
                case "save":
                    // EsdEditorScreen.SaveBank
                    var removals = Bank.HasFileRemovals;
                    Bank.SaveAllDirty(true, Data.Comments.OnSaved);
                    if (removals)
                        View.ActionManager.Clear();
                    return null;
                default:
                    throw new Exception(step[0]);
            }
            Flush();
            return null;
        }

        private object Describe(EsdFileWrapper file)
        {
            if (file.Esd == null)
                return new { file.Name, file.EntryName, Error = file.LoadError };
            Data.Comments.EnsureLoaded(file);
            return new
            {
                file.Name,
                file.EntryName,
                Alias = Data.Aliases.FileAlias(file),
                file.IsDlse,
                Data = Hash(file.IsDlse ? file.ToDlse().Write(DCXType.None) : file.Esd.Write(DCXType.None)),
                Compression = (file.DlseSource?.Original.Compression ?? file.Esd.Compression).ToString(),
                Machines = file.Esd.StateGroups.Keys.OrderBy(id => EsdLayout.IsSubMachine(id) ? 1 : 0).ThenBy(id => EsdLayout.IsSubMachine(id) ? EsdLayout.SubMachineTop - id : id)
                    .Select(id => $"{id} {EsdLayout.MachineLabel(id)} {file.Esd.StateGroups[id].Count} {Data.Aliases.MachineDisplayName(file, id)}").ToArray(),
                States = file.StateNames.OrderBy(s => s.Key).Select(s => $"{s.Key.Item1} {s.Key.Item2} {s.Value}").ToArray(),
                Comments = Comments(file)
            };
        }

        /// <summary>By where C# would write them</summary>
        /// <summary>Those that have a block</summary>
        private object Comments(EsdFileWrapper file)
        {
            var lost = (ConditionalWeakTable<ESD, Dictionary<string, Dictionary<string, string>>>)typeof(EsdComments).GetField("Orphans", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(Data.Comments);
            var hasLost = lost.TryGetValue(file.Esd, out var own);
            lost.Remove(file.Esd);
            var comments = typeof(EsdComments).GetMethod("Collect", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(Data.Comments, [file.Esd]);
            if (hasLost)
                lost.Add(file.Esd, own);
            return comments;
        }
    }

    /// <summary>What the user is told</summary>
    private sealed class Told(List<string> messages) : ILoggerProvider, ILogger
    {
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Warning;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (IsEnabled(level))
            {
                messages.Add(format(state, error));
                if (error != null)
                    Console.Error.WriteLine(error);
            }
        }
        public void Dispose() { }
    }
}
