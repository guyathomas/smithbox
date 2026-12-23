using System.Globalization;
using System.Reflection;
using System.Text.Json;
using Havok;
using Havok.Files;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Interface;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.HavokBankCheck;

public sealed class HavokBankCheck : IFixtureGenerator
{
    public string Crate => "ed-havok";

    private record Game(ProjectType Type, string Havok, HavokProfile Profile, DCXType Outer, DCXType Inner, bool Old);

    private static readonly Game[] Games =
    [
        new(ProjectType.DES, "packfile/des", HavokProfile.DES, DCXType.DCX_EDGE, DCXType.DCX_EDGE, true),
        new(ProjectType.DS1, "packfile/ds1", HavokProfile.DS1, DCXType.None, DCXType.DCX_DFLT_10000_24_9, true),
        new(ProjectType.DS1R, "tagfile/ds1r", HavokProfile.DS1R, DCXType.DCX_DFLT_10000_24_9, DCXType.DCX_DFLT_10000_24_9, true),
        new(ProjectType.DS2, "packfile/ds2", HavokProfile.DS2, DCXType.DCX_DFLT_10000_24_9, DCXType.DCX_DFLT_10000_24_9, false),
        new(ProjectType.DS2S, "packfile/ds3", HavokProfile.DS2S, DCXType.DCX_DFLT_10000_24_9, DCXType.DCX_DFLT_10000_24_9, false),
        new(ProjectType.BB, "packfile/bb", HavokProfile.BB, DCXType.DCX_DFLT_10000_44_9, DCXType.DCX_DFLT_10000_44_9, false),
        new(ProjectType.DS3, "packfile/ds3", HavokProfile.DS3, DCXType.DCX_DFLT_10000_44_9, DCXType.DCX_DFLT_10000_44_9, false),
        new(ProjectType.SDT, "tagfile/sdt", HavokProfile.SDT, DCXType.DCX_DFLT_11000_44_9, DCXType.DCX_DFLT_11000_44_9, false),
        new(ProjectType.ER, "tagfile/er", HavokProfile.ER, DCXType.DCX_DFLT_11000_44_9_15, DCXType.DCX_DFLT_11000_44_9_15, false),
        new(ProjectType.NR, "tagfile/nr", HavokProfile.NR, DCXType.DCX_DFLT_11000_44_9_15, DCXType.DCX_DFLT_11000_44_9_15, false),
        new(ProjectType.DB_NT, "tagfile/db_nt", HavokProfile.DB_NT, DCXType.None, DCXType.DCX_DFLT_11000_44_9_15, false),
        new(ProjectType.AC6, "tagfile/ac6", HavokProfile.AC6, DCXType.DCX_DFLT_11000_44_9_15, DCXType.DCX_DFLT_11000_44_8, false),
    ];

    private static byte[] Ours, Vanilla, User, Compendium;
    private static Game Current;
    private static bool Same;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(HavokBankCheck).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        LOC.Setup();
        LOC.Load();
        Lines.Print = Environment.GetEnvironmentVariable("CHECK_PRINT") == "1";
        StudioCore.Smithbox.SbLoggerFactory = new Microsoft.Extensions.Logging.LoggerFactory([new Lines()]);
        var made = Path.Join(root, "..", "crates", "sb-havok", "tests", "fixtures");
        var seeds = int.Parse(Environment.GetEnvironmentVariable("CHECK_SEEDS") ?? "20");
        var first = int.Parse(Environment.GetEnvironmentVariable("CHECK_FROM") ?? "0");
        var output = Environment.GetEnvironmentVariable("CHECK_OUT");
        foreach (var game in Games)
        {
            Current = game;
            var file = File.ReadAllBytes(Path.Join(made, game.Havok + ".hkx"));
            var document = HavokFile.Read(file, game.Profile);
            ((dynamic)document.Root).m_namedVariants[0].m_name = "ours";
            Ours = HavokFile.Write(document);
            ((dynamic)document.Root).m_namedVariants[0].m_name = "vanilla";
            Vanilla = HavokFile.Write(document);
            User = Compendium = null;
            if (game.Havok.StartsWith("tagfile"))
            {
                User = File.ReadAllBytes(Path.Join(made, game.Havok + "_uses_compendium.hkx"));
                Compendium = File.ReadAllBytes(Path.Join(made, game.Havok + "_compendium.hkx"));
            }

            if (User != null)
            {
                var types = HavokFile.ReadCompendium(Compendium, game.Profile);
                var plain = HavokFile.Read(User, game.Profile, types);
                File.WriteAllBytes(Path.Join(output, game.Type + "_plain.bin"), HavokFile.Write(plain));
                ((dynamic)plain.Root).m_namedVariants[0].m_name = "edit 0";
                File.WriteAllBytes(Path.Join(output, game.Type + "_edited.bin"), HavokFile.Write(plain));
                User = HavokFile.Write(HavokFile.Read(User, game.Profile, types)); // without the cycle that C# loses in reading
            }

            if (Environment.GetEnvironmentVariable("CHECK_FIXED") is { } only)
            {
                if (only != game.Type.ToString()) continue;
                foreach (var line in File.ReadAllLines(Path.Join(output, "..", "fixed.txt")))
                {
                    var (same, list) = (line.StartsWith("same "), line.Replace("same ", ""));
                    Same = same;
                    var temp = Directory.CreateTempSubdirectory("HavokBankFixed").FullName;
                    foreach (var (name, data) in Files(true).Concat(Files(false)))
                    {
                        Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, name)));
                        File.WriteAllBytes(Path.Join(temp, name), data);
                    }

                    var session = new Session(temp, Binders(game).ElementAt(1).Path);
                    Console.WriteLine("### " + line);
                    foreach (var command in list.Split(';'))
                    {
                        Lines.All.Clear();
                        var state = session.Run(command);
                        Console.WriteLine($"{command}\n    {string.Join("\n    ", state)}\n    log {string.Join("; ", Lines.All)}");
                    }
                    Directory.Delete(temp, true);
                }
                continue;
            }

            var cases = new List<object>();
            foreach (var (name, _) in Binders(game))
            foreach (var seed in Enumerable.Range(first, seeds))
                cases.Add(Run($"{game.Type} {name} {seed}", name, new Random(seed * 31 + name.Length)));
            File.WriteAllText(Path.Join(output, game.Type + ".json"), JsonSerializer.Serialize(new
            {
                Game = game.Type.ToString(), Vanilla = Convert.ToBase64String(Vanilla), Packed = Convert.ToBase64String(DCX.Compress(Vanilla, game.Inner)),
                Files = Files(true).Concat(Files(false)).ToDictionary(f => f.Path, f => Convert.ToBase64String(f.Data)), Cases = cases
            }, new JsonSerializerOptions { WriteIndented = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping }));
            Console.WriteLine($"{game.Type}: {cases.Count}");
        }
    }

    /// <summary>The binders of a game, and their category.</summary>
    private static IEnumerable<(string Path, HavokCategoryMode Category)> Binders(Game game)
    {
        var dcx = game.Outer == DCXType.None ? "" : ".dcx";
        if (game.Type is ProjectType.DS2 or ProjectType.DS2S)
        {
            yield return ("/model/chr/c1000.bnd", HavokCategoryMode.Character);
            yield return ("/model/chr/c2000.bnd", HavokCategoryMode.Character);
            yield return ("/model/map/m10.hkxbhd", HavokCategoryMode.Map_Collision);
            yield break;
        }
        yield return ("/chr/c0000.chrbnd" + dcx, HavokCategoryMode.Character);
        yield return ("/chr/c1000.chrbnd" + dcx, HavokCategoryMode.Character);
        if (game.Type is ProjectType.DES or ProjectType.DS1)
        {
            yield return ("/map/m10/h0000.hkx", HavokCategoryMode.Map_Collision);
            yield return ("/map/m10/h0001.hkx.dcx", HavokCategoryMode.Map_Collision);
        }
        else
            yield return ("/map/m10/m10.hkxbhd", HavokCategoryMode.Map_Collision);
    }

    private static IEnumerable<(string Path, byte[] Data)> Files(bool isProject)
    {
        var game = Current;
        var folder = isProject ? "project" : "game";
        var number = 0;
        BinderFile File(string name, int id, byte[] data) => new((number++ % 3) switch { 0 => Binder.FileFlags.Flag1, 1 => 0, _ => Binder.FileFlags.Flag1 | Binder.FileFlags.Flag2 }, id, name, data);
        byte[] Packed(byte[] data) => DCX.Compress(data, game.Inner);
        foreach (var (path, category) in Binders(game))
        {
            number = 0;
            var files = new List<BinderFile>();
            var isSecond = path.Contains("c1000.chr") || path.Contains("c2000");
            if (category == HavokCategoryMode.Map_Collision)
            {
                files.Add(File("h0000.hkx.dcx", 100, Packed(isProject ? Ours : Vanilla)));
                files.Add(File("h0001.hkx.dcx", 50, Packed(Vanilla)));
                files.Add(File("h0002.HKX", 51, Vanilla));
                if (Compendium != null) files.Add(File("m10.compendium.dcx", 52, Packed(Compendium)));
                if (User != null) files.Add(File("h0003.hkx.dcx", 53, Packed(User)));
            }
            else if (isSecond)
            {
                files.Add(File("x.hkx", 7, isProject ? Ours : Vanilla));
                files.Add(File("A.hkx", 3, Vanilla));
                files.Add(File("y.b.hkx.dcx", 200, Packed(Vanilla)));
                if (Same) files.Add(File("x.hkx", 201, Vanilla));
                if (Same) { var bad = Packed(Vanilla); bad.AsSpan(bad.Length / 2, 200).Fill(0x55); files.Add(File("bad.hkx.dcx", 202, bad)); }
            }
            else
            {
                files.Add(File("a.hkx", 10, isProject ? Ours : Vanilla));
                files.Add(File("sub/b.hkx", 12, Vanilla));
                files.Add(File("c.hkx.dcx", 5, Packed(isProject ? Vanilla : Ours)));
                files.Add(new BinderFile(Binder.FileFlags.Flag1 | Binder.FileFlags.Compressed, 11, "readme.txt", "smithbox smithbox smithbox smithbox"u8.ToArray()) { CompressionType = DCXType.Zlib });
                files.Add(File("d.HKX", 300, Ours));
                files.Add(File("e.f.hkx", 301, Ours));
                if (isProject) files.Add(File("added.hkx", 302, Ours));
                if (!isProject) files.Add(File("gone.hkx", 303, Ours));
                if (User != null)
                {
                    files.Add(File("user.hkx", 304, User));
                    files.Add(File("c0000.compendium", 305, Compendium));
                }
            }

            if (HavokBank.IsLooseFile(new FileDictionaryEntry { Path = path }))
            {
                var data = isProject ? Ours : Vanilla;
                yield return (folder + path, path.EndsWith(".dcx") ? Packed(data) : data);
            }
            else if (path.EndsWith("bhd"))
            {
                byte[] header, contents;
                if (game.Old) new BXF3 { Files = files, Version = "07D7R6", BigEndian = game.Type == ProjectType.DES, Format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression | (game.Type == ProjectType.DES ? Binder.Format.BigEndian : 0) }.Write(out header, out contents);
                else new BXF4 { Files = files, Version = "07D7R6", Unk04 = true, Extended = (byte)(game.Type >= ProjectType.ER ? 4 : 0) }.Write(out header, out contents);
                yield return (folder + path, header);
                yield return (folder + path[..^3] + "bdt", contents);
            }
            else if (game.Old)
                yield return (folder + path, new BND3 { Files = files, Version = "07D7R6", BigEndian = game.Type == ProjectType.DES, Format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression | (game.Type == ProjectType.DES ? Binder.Format.BigEndian : 0), Unk18 = game.Type == ProjectType.DES ? int.MinValue : 0 }.Write(game.Outer));
            else
                yield return (folder + path, new BND4 { Files = files, Version = "15B27B18", Unk05 = true, Extended = (byte)(game.Type is ProjectType.ER or ProjectType.AC6 or ProjectType.NR ? 4 : 0) }.Write(game.Outer));
        }
    }

    private static object Run(string name, string path, Random random)
    {
        var temp = Directory.CreateTempSubdirectory("HavokBankCheck").FullName;
        try
        {
            foreach (var (file, data) in Files(true).Concat(Files(false)))
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, file)));
                File.WriteAllBytes(Path.Join(temp, file), data);
            }

            var session = new Session(temp, path);
            var commands = new List<string>();
            var states = new List<string[]>();
            var logs = new List<string[]>();
            for (var i = 0; i < 25; i++)
            {
                var command = i == 24 ? "save" : session.Next(random, i);
                if (command == null) continue;
                commands.Add(command);
                Lines.All.Clear();
                states.Add(session.Run(command));
                logs.Add([.. Lines.All]);
            }

            return new { Name = name, Binder = path, Unmodified = session.Unmodified, Commands = commands, States = states, Logs = logs, Statuses = session.Statuses() };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private sealed class Session
    {
        private static readonly DCXType[] Kinds = [DCXType.DCX_EDGE, DCXType.DCX_DFLT_10000_24_9, DCXType.DCX_DFLT_10000_44_9, DCXType.DCX_DFLT_11000_44_8, DCXType.DCX_DFLT_11000_44_9, DCXType.DCX_DFLT_11000_44_9_15];
        private readonly string Folder, Main;
        private readonly HavokBank Bank;
        private readonly ActionManager Actions = new();
        private readonly HavokCategoryMode Category;
        private readonly Dictionary<string, FileDictionaryEntry> Entries = [];
        private int Edits, Done, Undone;
        public bool Unmodified;

        public Session(string folder, string path)
        {
            (Folder, Main) = (folder, path);
            var project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = Current.Type, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game") }
            };
            project.VFS = new ProjectVFS(project);
            project.VFS.Initialize();
            Bank = new HavokBank(project) { AllowUnmodifiedSave = () => Unmodified };
            Bank.GetPinnedWrappers = () => [.. Actions.GetHistory().OfType<IHavokBinderAction>().SelectMany(a => a.Wrappers)];
            Bank.GetPinnedBinders = () => [.. Actions.GetHistory().OfType<IHavokBinderAction>().Select(a => a.BinderEntry)];
            Category = Binders(Current).First(b => b.Path == path).Category;
            Unmodified = path.Length % 2 == 0;
            Open(path);
        }

        private bool IsCombined => Bank.IsCombinedCategory(Category);
        private FileDictionaryEntry Entry => Entries[Main];

        private FileDictionaryEntry Open(string path, bool again = false)
        {
            if (!Entries.TryGetValue(path, out var entry))
            {
                var name = Path.GetFileName(path);
                Entries[path] = entry = new FileDictionaryEntry { Path = path, Folder = Path.GetDirectoryName(path), Filename = name.Split('.')[0], Extension = name.Split('.')[1] };

            }
            if (again || !Bank.GetBank(Category).ContainsKey(entry)) Bank.PopulateFiles(Bank.GetBank(Category), entry, IsCombined, again);
            return entry;
        }

        private List<string> Names(FileDictionaryEntry entry) => Bank.GetBank(Category)[entry].Keys.ToList();

        /// <summary>A command that does something.</summary>
        public string Next(Random random, int number)
        {
            var isLoose = HavokBank.IsLooseFile(Entry);
            var names = Names(Entry);
            var havok = names.Where(n => n.Contains(".hk", StringComparison.OrdinalIgnoreCase)).ToList();
            string[] Some(IEnumerable<string> from)
            {
                var all = from.ToArray();
                random.Shuffle(all);
                return all.Take(random.Next(1, 4)).ToArray();
            }
            string One(List<string> from) => from.Count == 0 ? null : from[random.Next(from.Count)];
            var other = Binders(Current).Select(b => b.Path).FirstOrDefault(p => p != Main && !Main.StartsWith("/map") && !Main.Contains("/map/") && !p.Contains("/map/"));
            switch (random.Next(isLoose ? 5 : 19))
            {
                case 0 or 1: return One(havok) is { } target ? "edit " + target : null;
                case 2: return "save";
                case 3: return One(havok) is { } shown ? "savefile " + shown : null;
                case 4: return "reopen";
                case 5 or 6:
                {
                    var free = names.Where(n => !n.Contains('/') && (n.EndsWith(".hkx") || n.EndsWith(".hkx.dcx"))).ToList();
                    return free.Count == 0 ? null : "paste " + string.Join('|', Some(free));
                }
                case 7 when other != null:
                {
                    var there = Names(Open(other)).Where(n => !n.Contains('/') && n.EndsWith(".hkx")).ToList();
                    return there.Count == 0 ? null : "paste " + string.Join('|', Some(there)) + " from " + other;
                }
                case 8 when other != null: return One(Names(Open(other)).Where(n => n.Contains(".hkx")).ToList()) is { } far ? $"edit {far} in {other}" : null;
                case 9: return names.Count > 3 ? "delete " + string.Join('|', Some(names).Take(names.Count - 2)) : null;
                case 10 or 11: return One(names) is { } old ? $"rename {old} to {(random.Next(3) == 0 ? "R.x" : "r")}{number}" : null;
                case 12: return names.Count > 0 && !names[^1].Contains('/') ? $"insert {(random.Next(2) == 0 ? "a.hkx" : "i.hkx.dcx")}|i{number}.hkx" : null;
                case 13:
                {
                    var plain = names.Where(n => !n.EndsWith(".dcx")).ToList();
                    if (plain.Count == 0 || (Current.Type >= ProjectType.ER && !names.Any(n => n.EndsWith(".dcx")))) return null;
                    if (names.First(n => n.EndsWith(".dcx") || n == plain[0]) is { } first && Current.Type >= ProjectType.ER && !names.Any(n => n.EndsWith(".hkx.dcx"))) return null;
                    return "compress " + string.Join('|', Some(plain));
                }
                case 14 or 15:
                {
                    var packed = names.Where(n => n.EndsWith(".hkx.dcx")).ToList();
                    if (packed.Count == 0) return null;
                    var (chosen, kind) = (Some(packed), Kinds[random.Next(Kinds.Length)]);
                    return chosen.All(n => KindOf(n) == kind) ? null : $"recompress {string.Join('|', chosen)} {kind}";
                }
                case 16 or 17 when Done > 0: return "undo";
                case 18 when Undone > 0: return "redo";
                default: return null;
            }
        }

        private DCXType KindOf(string name)
        {
            var method = typeof(HavokBank).GetMethod("GetBinderForRead", BindingFlags.Instance | BindingFlags.NonPublic);
            var binder = (IBinder)method.Invoke(Bank, [Entry, IsCombined, null]);
            var data = binder.Files.First(f => f.Name == name).Bytes.ToArray();
            if (!DCX.Is(data)) return DCXType.None;
            DCX.Decompress(data, out var kind);
            return kind;
        }

        public string[] Run(string command)
        {
            var (verb, rest) = command.Split(' ', 2) is [var first, var second] ? (first, second) : (command, "");
            var action = new HavokFileView.FileAction { BankDict = Bank.GetBank(Category), BinderEntry = Entry };
            switch (verb)
            {
                case "reopen":
                    Open(Main, true);
                    break;
                case "edit":
                    var (file, entry) = rest.Contains(" in ") ? (rest.Split(" in ")[0], Open(rest.Split(" in ")[1])) : (rest, Entry);
                    Bank.LoadHavokFile(Bank.GetBank(Category), entry, file, IsCombined, "", "");
                    var wrapper = Bank.GetFileWrapper(Category, entry, file);
                    if (wrapper?.Root == null) return ["!failed"];
                    ((dynamic)wrapper.Root).m_namedVariants[0].m_name = $"edit {Edits++}";
                    wrapper.IsDirty = true;
                    break;
                case "paste":
                    var parts = rest.Split(" from ");
                    action.ClipboardBinder = parts.Length > 1 ? Open(parts[1]) : Entry;
                    action.ClipboardFiles = [.. parts[0].Split('|')];
                    Execute(IsCombined ? Bank.PasteCombinedHavokFile(action) : Bank.PasteHavokFile(action));
                    break;
                case "delete":
                    action.MultipleFilePaths = [.. rest.Split('|')];
                    Execute(IsCombined ? Bank.DeleteCombinedHavokFile(action) : Bank.DeleteHavokFile(action));
                    break;
                case "rename":
                    (action.FilePath, action.NewFilename) = (rest.Split(" to ")[0], rest.Split(" to ")[1]);
                    Execute(IsCombined ? Bank.RenameCombinedHavokFile(action) : Bank.RenameHavokFile(action));
                    break;
                case "insert":
                    action.Inserts = [.. rest.Split('|').Select(n => new HavokFileView.FileAction.NewFileInsert { FilePath = "/somewhere/" + n, FileData = n.EndsWith(".dcx") ? DCX.Compress(Vanilla, Current.Inner) : Vanilla })];
                    Execute(IsCombined ? Bank.InsertCombinedHavokFile(action) : Bank.InsertHavokFile(action));
                    break;
                case "compress":
                    action.MultipleFilePaths = [.. rest.Split('|')];
                    Execute(IsCombined ? Bank.CompressCombinedHavokFile(action) : Bank.CompressHavokFile(action));
                    break;
                case "recompress":
                    action.MultipleFilePaths = [.. rest.Split(' ')[0].Split('|')];
                    action.NewCompressionType = Enum.Parse<DCXType>(rest.Split(' ')[1]);
                    Execute(IsCombined ? Bank.ChangeCompressionCombinedHavokFile(action) : Bank.ChangeCompressionHavokFile(action));
                    break;
                case "undo":
                    Actions.UndoAction();
                    (Done, Undone) = (Done - 1, Undone + 1);
                    break;
                case "redo":
                    Actions.RedoAction();
                    (Done, Undone) = (Done + 1, Undone - 1);
                    break;
                case "save":
                    Bank.SaveAllHavokFiles(_ => { });
                    Bank.Saves.Finish();
                    return [.. Dirty(), .. Entries.Keys.SelectMany(Describe)];
                case "savefile":
                    // As a view that shows the file
                    Bank.LoadHavokFile(Bank.GetBank(Category), Entry, rest, IsCombined, "", "");
                    if (Bank.GetFileWrapper(Category, Entry, rest)?.Root == null) return ["!failed"];
                    Bank.SaveHavokFile(Category, Entry, rest, _ => { });
                    Bank.Saves.Finish();
                    return [.. Dirty(), .. Entries.Keys.SelectMany(Describe)];
                default:
                    throw new NotSupportedException(command);
            }

            return [.. Names(Entry), .. Dirty()];
        }

        private IEnumerable<string> Dirty() => Bank.GetDirtyFiles().Select(f => "* " + f).Order(StringComparer.Ordinal);

        private void Execute(HavokBinderAction action)
        {
            if (action == null) return;
            Actions.ExecuteAction(action);
            (Done, Undone) = (Done + 1, 0);
        }

        private IEnumerable<string> Describe(string path)
        {
            var data = File.ReadAllBytes(Path.Join(Folder, "project", path));
            if (HavokBank.IsLooseFile(Entries[path]))
                return [path, Describe(new BinderFile(Binder.FileFlags.Flag1, 0, "", data))];
            var kind = DCXType.None;
            var plain = DCX.Is(data) ? DCX.Decompress(data, out kind).ToArray() : data;
            var result = new List<string>();
            List<BinderFile> files;
            string rest;
            if (path.EndsWith("bhd"))
            {
                var contents = File.ReadAllBytes(Path.Join(Folder, "project", path[..^3] + "bdt"));
                files = BXF3.IsBHD(data) ? BXF3.Read(data, contents).Files : BXF4.Read(data, contents).Files;
                rest = $"{Hash(contents):x8}";
            }
            else
            {
                files = BND3.Is(plain) ? BND3.Read(plain).Files : BND4.Read(plain).Files;
                rest = "";
            }

            return [$"{path} {kind} {Hash(plain):x8} {rest}", .. files.Select(Describe)];
        }

        private static uint Hash(byte[] data) => data.Aggregate(2166136261u, (hash, b) => (hash ^ b) * 16777619);

        private static string Describe(BinderFile file)
        {
            var type = DCXType.None;
            var data = file.Bytes.ToArray();
            try { if (DCX.Is(data)) data = DCX.Decompress(data, out type).ToArray(); } catch (Exception) { return $"{file.Name} damaged"; }
            return $"{file.Name}|{file.ID}|{(int)file.Flags}|{file.CompressionType}|{type}|{Hash(data):x8}";
        }

        public SortedDictionary<string, string> Statuses()
        {
            var statuses = new SortedDictionary<string, string>(StringComparer.Ordinal);
            foreach (var name in Names(Entry))
            {
                var status = VanillaStatus.None;
                for (var i = 0; i < 2000 && status == VanillaStatus.None; i++)
                {
                    status = Bank.EntryStatus(Entry, IsCombined, name);
                    if (status == VanillaStatus.None) Thread.Sleep(5);
                }

                statuses[name] = status.ToString();
            }

            return statuses;
        }
    }
}

internal sealed class Lines : Microsoft.Extensions.Logging.ILoggerProvider, Microsoft.Extensions.Logging.ILogger
{
    public static readonly List<string> All = [];
    public static bool Print;
    public Microsoft.Extensions.Logging.ILogger CreateLogger(string name) => this;
    public void Dispose() { }
    public IDisposable BeginScope<T>(T state) => null;
    public bool IsEnabled(Microsoft.Extensions.Logging.LogLevel level) => true;
    public void Log<T>(Microsoft.Extensions.Logging.LogLevel level, Microsoft.Extensions.Logging.EventId id, T state, Exception error, Func<T, Exception, string> text)
    {
        var line = $"{level}: {text(state, error)}" + (error == null ? "" : $" << {error.GetType().Name}: {error.Message}");
        lock (All) All.Add(line);
        if (Print) Console.WriteLine(line + (error == null ? "" : "\n" + error.StackTrace));
    }
}
