using System.Globalization;
using System.Reflection;
using Havok;
using Havok.Files;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.HavokBankFiles;

/// <summary>
/// What the Havok Editor's file actions and saves make of the binders of a small project of Sekiro. Each case is a list of
/// commands, with the files of the binder on the disk after each save.
/// </summary>
/// <remarks>
/// On Linux the names of files are split at "/" only. The application looks for "\" when it makes a name unique, so files whose
/// names have a folder are never pasted where their name is taken.
/// </remarks>
public sealed class HavokBankFiles : IFixtureGenerator
{
    public string Crate => "ed-havok";

    private const string Behaviors = "/chr/c0000.behbnd.dcx";
    private const string Characters = "/chr/c0000.chrbnd.dcx";
    private const string Collisions = "/map/m10/m10.hkxbhd";
    private const string Loose = "/map/m10/h0000.hkx";
    private const string LoosePacked = "/map/m10/h0001.hkx.dcx";

    private static byte[] Ours;
    private static byte[] Vanilla;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(HavokBankFiles).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        var made = Path.Join(root, "..", "crates", "ed-havok", "tests", "fixtures", "doc_model");
        Ours = File.ReadAllBytes(Path.Join(made, "sdt.hkx"));
        var document = HavokFile.Read(Ours, HavokProfile.SDT);
        ((dynamic)document.Root).m_namedVariants[0].m_name = "vanilla";
        Vanilla = HavokFile.Write(document);

        fixtures.Json("bank/cases.json", new
        {
            Files = Files(true).Concat(Files(false)).ToDictionary(f => f.Path, f => Convert.ToBase64String(f.Data)),
            Cases = Cases().Select(Run).ToArray()
        });
    }

    private static IEnumerable<(string Path, byte[] Data)> Files(bool isProject)
    {
        var folder = isProject ? "project" : "game";
        BinderFile File(string name, int id, byte[] data) => new(Binder.FileFlags.Flag1, id, name, data);
        var small = new List<BinderFile>
        {
            File("Behaviors/c0000.hkx", 0, isProject ? Ours : Vanilla), File("Behaviors/c0000.hkx", 1, Vanilla),
            File("Behaviors/c0001.hkx.dcx", 5, DCX.Compress(Ours, DCXType.DCX_DFLT_11000_44_8)),
            File("c0000.hkx", 3, Vanilla),
            new(Binder.FileFlags.Flag1 | Binder.FileFlags.Compressed, 4, "readme.txt", "smithbox"u8.ToArray()) { CompressionType = DCXType.Zlib },
        };
        if (isProject)
            small.Insert(3, File("Characters/c0000.hkx", 100, Ours));
        yield return (folder + Behaviors, new BND4 { Files = small, Version = "07D7R6" }.Write(DCXType.DCX_DFLT_11000_44_9));

        var plain = new List<BinderFile> { File("a.hkx", 10, Ours), File("b.hkx", 11, Vanilla), File("sub/c.hkx", 20, Ours) };
        yield return (folder + Characters, new BND4 { Files = plain, Version = "07D7R6" }.Write(DCXType.DCX_DFLT_10000_44_9));

        var pair = new BXF4 { Files = [File("h0000.hkx.dcx", 0, DCX.Compress(Ours, DCXType.DCX_DFLT_11000_44_9)), File("h0001.hkx.dcx", 1, DCX.Compress(Vanilla, DCXType.DCX_DFLT_11000_44_9))], Version = "07D7R6" };
        pair.Write(out byte[] header, out byte[] data);
        yield return (folder + Collisions, header);
        yield return (folder + Collisions[..^3] + "bdt", data);
        yield return (folder + Loose, Ours);
        yield return (folder + LoosePacked, DCX.Compress(Ours, DCXType.DCX_DFLT_10000_24_9));
    }

    /// <summary>The binder, and what is done with it.</summary>
    private static IEnumerable<(string Name, string Path, string[] Commands)> Cases()
    {
        yield return ("edit", Behaviors, ["edit Behaviors/c0000.hkx", "edit Behaviors/c0001.hkx.dcx", "save", "edit c0000.hkx", "save"]);
        yield return ("pair", Collisions, ["edit h0000.hkx.dcx", "save", "delete h0001.hkx.dcx", "save", "undo", "save"]);
        yield return ("loose", Loose, ["edit h0000.hkx", "save"]);
        yield return ("loose packed", LoosePacked, ["edit h0001.hkx.dcx", "save"]);
        string[] steps =
        [
            "paste c0000.hkx", "paste c0000.hkx|readme.txt from " + Characters, "paste a.hkx|sub/c.hkx from " + Characters, "delete Behaviors/c0001.hkx.dcx|c0000.hkx",
            "rename Characters/c0000.hkx to hero", "rename Behaviors/c0001.hkx.dcx to other", "insert new.hkx", "insert Behaviors.hkx|c0000.hkx.dcx",
            "compress c0000.hkx|Behaviors/c0001.hkx.dcx|Characters/c0000.hkx", "recompress Behaviors/c0001.hkx.dcx|c0000.hkx DCX_DFLT_10000_44_9"
        ];
        foreach (var step in steps)
        {
            yield return (step, Behaviors, [step, "save", "undo", "save", "redo", "save"]);
            yield return ("edited, " + step, Behaviors, ["edit c0000.hkx", "edit Behaviors/c0001.hkx.dcx", "edit Characters/c0000.hkx", step, "save", "undo", "save"]);
        }
        yield return ("copied with edits", Behaviors, ["edit c0000.hkx", "paste c0000.hkx", "undo", "redo", "save", "edit c0000_1.hkx", "save", "undo", "save", "redo", "save"]);
        for (var seed = 0; seed < 40; seed++)
            yield return ($"random {seed}", Characters, Random(new Random(seed)).ToArray());
    }

    /// <summary>The commands only name files that are there.</summary>
    private static IEnumerable<string> Random(Random random)
    {
        var past = new Stack<List<string>>();
        var future = new Stack<List<string>>();
        var names = new List<string> { "a.hkx", "b.hkx", "sub/c.hkx" };
        for (var i = 0; i < 14; i++)
        {
            var target = names.Count == 0 ? null : names[random.Next(names.Count)];
            var next = names.ToList();
            string command = null;
            switch (random.Next(11))
            {
                case 0 when target != null && !target.Contains('/'):
                    command = "paste " + target;
                    next.Add(HavokBinderUtils.GetUniqueFileName(target, names, "hkx"));
                    break;
                case 1 when names.Count > 1:
                    command = "delete " + target;
                    next.Remove(target);
                    break;
                case 2 when target != null:
                    command = $"rename {target} to r{i}";
                    next[next.IndexOf(target)] = HavokBinderUtils.ReplaceFileName(target, "r" + i);
                    break;
                case 3 when names.Count > 0 && !names[^1].Contains('/'):
                    command = $"insert i{i}.hkx";
                    next.Add($"i{i}.hkx");
                    break;
                case 4 when target != null && !target.EndsWith(".dcx"):
                    command = "compress " + target;
                    next[next.IndexOf(target)] = target + ".dcx";
                    break;
                case 5 when target != null && target.EndsWith(".dcx"):
                    command = $"recompress {target} {(random.Next(2) == 0 ? "DCX_DFLT_10000_44_9" : "DCX_DFLT_11000_44_8")}";
                    break;
                case 6 or 7 when target != null:
                    yield return "edit " + target;
                    continue;
                case 8 when past.Count > 0:
                    yield return "undo";
                    future.Push(names);
                    names = past.Pop();
                    continue;
                case 9 when future.Count > 0:
                    yield return "redo";
                    past.Push(names);
                    names = future.Pop();
                    continue;
                case 10:
                    yield return "save";
                    continue;
            }

            if (command == null) continue;
            yield return command;
            past.Push(names);
            future.Clear();
            names = next;
        }

        yield return "save";
    }

    private static object Run((string Name, string Path, string[] Commands) test)
    {
        var temp = Directory.CreateTempSubdirectory("HavokBankFiles").FullName;
        try
        {
            foreach (var (path, data) in Files(true).Concat(Files(false)))
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, path)));
                File.WriteAllBytes(Path.Join(temp, path), data);
            }

            var session = new Session(temp, test.Path);
            return new { test.Name, Binder = test.Path, test.Commands, States = test.Commands.Select(session.Run).ToArray(), Statuses = session.Statuses() };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private sealed class Session
    {
        private readonly string Folder;
        private readonly HavokBank Bank;
        private readonly ActionManager Actions = new();
        private readonly HavokCategoryMode Category;
        private readonly FileDictionaryEntry Entry;
        private int Edits;

        public Session(string folder, string path)
        {
            Folder = folder;
            var project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor
                {
                    ProjectName = "Test", ProjectType = ProjectType.SDT, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game")
                }
            };
            project.VFS = new ProjectVFS(project);
            project.VFS.Initialize();
            Bank = new HavokBank(project) { AllowUnmodifiedSave = () => false };
            Bank.GetPinnedWrappers = () => [.. Actions.GetHistory().OfType<IHavokBinderAction>().SelectMany(a => a.Wrappers)];
            Bank.GetPinnedBinders = () => [.. Actions.GetHistory().OfType<IHavokBinderAction>().Select(a => a.BinderEntry)];
            Category = path.StartsWith("/map") ? HavokCategoryMode.Map_Collision : HavokCategoryMode.Character;
            Entry = Open(path);
        }

        private FileDictionaryEntry Open(string path)
        {
            var name = Path.GetFileName(path);
            var entry = new FileDictionaryEntry { Path = path, Folder = Path.GetDirectoryName(path), Filename = name.Split('.')[0], Extension = name.Split('.')[1] };
            Bank.PopulateFiles(Bank.GetBank(Category), entry, Bank.IsCombinedCategory(Category));
            return entry;
        }

        /// <summary>The answer is what is unsaved, or after a save the files of the binder.</summary>
        public string[] Run(string command)
        {
            var (verb, rest) = command.Split(' ', 2) is [var first, var second] ? (first, second) : (command, "");
            var action = new HavokFileView.FileAction { BankDict = Bank.GetBank(Category), BinderEntry = Entry };
            var isCombined = Bank.IsCombinedCategory(Category);
            switch (verb)
            {
                case "edit":
                    Bank.LoadHavokFile(Bank.GetBank(Category), Entry, rest, isCombined, "", "");
                    var wrapper = Bank.GetFileWrapper(Category, Entry, rest);
                    ((dynamic)wrapper.Root).m_namedVariants[0].m_name = $"edit {Edits++}";
                    wrapper.IsDirty = true;
                    break;
                case "paste":
                    var parts = rest.Split(" from ");
                    action.ClipboardBinder = parts.Length > 1 ? Open(parts[1]) : Entry;
                    action.ClipboardFiles = [.. parts[0].Split('|')];
                    Execute(isCombined ? Bank.PasteCombinedHavokFile(action) : Bank.PasteHavokFile(action));
                    break;
                case "delete":
                    action.MultipleFilePaths = [.. rest.Split('|')];
                    Execute(isCombined ? Bank.DeleteCombinedHavokFile(action) : Bank.DeleteHavokFile(action));
                    break;
                case "rename":
                    (action.FilePath, action.NewFilename) = (rest.Split(" to ")[0], rest.Split(" to ")[1]);
                    Execute(isCombined ? Bank.RenameCombinedHavokFile(action) : Bank.RenameHavokFile(action));
                    break;
                case "insert":
                    action.Inserts = [.. rest.Split('|').Select(n => new HavokFileView.FileAction.NewFileInsert { FilePath = "/somewhere/" + n, FileData = Vanilla })];
                    Execute(isCombined ? Bank.InsertCombinedHavokFile(action) : Bank.InsertHavokFile(action));
                    break;
                case "compress":
                    action.MultipleFilePaths = [.. rest.Split('|')];
                    Execute(isCombined ? Bank.CompressCombinedHavokFile(action) : Bank.CompressHavokFile(action));
                    break;
                case "recompress":
                    action.MultipleFilePaths = [.. rest.Split(' ')[0].Split('|')];
                    action.NewCompressionType = Enum.Parse<DCXType>(rest.Split(' ')[1]);
                    Execute(isCombined ? Bank.ChangeCompressionCombinedHavokFile(action) : Bank.ChangeCompressionHavokFile(action));
                    break;
                case "undo":
                    Actions.UndoAction();
                    break;
                case "redo":
                    Actions.RedoAction();
                    break;
                case "save":
                    Bank.SaveAllHavokFiles(_ => { });
                    Bank.Saves.Finish();
                    return [.. Saved().Select(Describe)];
                default:
                    throw new NotSupportedException(command);
            }

            return [.. Bank.GetBank(Category)[Entry].Keys];
        }

        private void Execute(HavokBinderAction action)
        {
            if (action != null) Actions.ExecuteAction(action);
        }

        private IEnumerable<BinderFile> Saved()
        {
            var path = Path.Join(Folder, "project", Entry.Path);
            if (path.EndsWith("bhd"))
                return BXF4.Read(File.ReadAllBytes(path), File.ReadAllBytes(path[..^3] + "bdt")).Files;
            return HavokBank.IsLooseFile(Entry) ? [new BinderFile(Binder.FileFlags.Flag1, 0, "", File.ReadAllBytes(path))] : BND4.Read(File.ReadAllBytes(path)).Files;
        }

        private static string Describe(BinderFile file)
        {
            var type = DCXType.None;
            var data = file.Bytes.ToArray();
            if (DCX.Is(data)) data = DCX.Decompress(data, out type).ToArray();
            var hash = data.Aggregate(2166136261u, (hash, b) => (hash ^ b) * 16777619);
            return $"{file.Name}|{file.ID}|{(int)file.Flags}|{file.CompressionType}|{type}|{hash:x8}";
        }

        /// <summary>How the saved files compare with those of the game.</summary>
        public SortedDictionary<string, string> Statuses()
        {
            var statuses = new SortedDictionary<string, string>(StringComparer.Ordinal);
            foreach (var name in Bank.GetBank(Category)[Entry].Keys)
            {
                var status = VanillaStatus.None;
                for (var i = 0; i < 2000 && status == VanillaStatus.None; i++)
                {
                    status = Bank.EntryStatus(Entry, Bank.IsCombinedCategory(Category), name);
                    if (status == VanillaStatus.None) Thread.Sleep(5);
                }

                statuses[name] = status.ToString();
            }

            return statuses;
        }
    }
}
