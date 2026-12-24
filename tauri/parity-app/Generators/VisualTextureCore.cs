using Microsoft.Extensions.Logging;
using SixLabors.ImageSharp;
using SixLabors.ImageSharp.PixelFormats;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.TextureViewer;
using StudioCore.Interface;
using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.VisualTextureCoreFixtures;

/// <summary>
/// Small games and projects with textures in containers of every kind (project_*.json): what C# loads of them, how it compares them with
/// the game's, random edits made with its commands and actions and what they leave, and the files that it saves and copies. File contents
/// are in Base64.
/// </summary>
public sealed class VisualTextureCore : IFixtureGenerator
{
    public string Crate => "ed-texture";

    public void Generate(Fixtures fixtures)
    {
        SetUp();
        foreach (var project in Project.Cases())
        {
            var temp = Directory.CreateTempSubdirectory("VisualTextureCore").FullName;
            try
            {
                fixtures.Json($"core/project_{project.Name}.json", project.Run(temp));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
    }

    private static void SetUp()
    {
        var root = typeof(VisualTextureCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        CFG.Current.Project.Project_Scan_Directory_For_Additions = true;
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));
    }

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

/// <summary>Textures and TPFs of random content.</summary>
public static class Make
{
    private static readonly (DDS.DXGI_FORMAT dxgi, string fourCC, int block, byte format)[] Formats =
    [
        (DDS.DXGI_FORMAT.BC1_UNORM, "DXT1", 8, 0), (DDS.DXGI_FORMAT.BC3_UNORM, "DXT5", 16, 5), (DDS.DXGI_FORMAT.BC7_UNORM, "DX10", 16, 102), (DDS.DXGI_FORMAT.BC1_UNORM_SRGB, "DX10", 8, 0)
    ];

    private static byte[] Random(Random random, int count)
    {
        var bytes = new byte[count];
        random.NextBytes(bytes);
        return bytes;
    }

    /// <summary>A DDS file as the games have them, with random blocks.</summary>
    public static byte[] Dds(Random random, int kind, int width, int height, int mips)
    {
        var (dxgi, fourCC, block, _) = Formats[kind];
        using var stream = new MemoryStream();
        using var bw = new BinaryWriter(stream);
        bw.Write(Encoding.ASCII.GetBytes("DDS "));
        var size = (width + 3) / 4 * ((height + 3) / 4) * block;
        foreach (var number in new[] { 124, 0xA1007, height, width, size, 1, mips })
            bw.Write(number);
        bw.Write(new byte[44]);
        bw.Write(32);
        bw.Write(4);
        bw.Write(Encoding.ASCII.GetBytes(fourCC));
        bw.Write(new byte[20]);
        bw.Write(mips > 1 ? 0x401008 : 0x1000);
        bw.Write(new byte[16]);
        if (fourCC == "DX10")
        {
            foreach (var number in new[] { (int)dxgi, 3, 0, 1, 0 })
                bw.Write(number);
        }
        for (var level = 0; level < mips; level++)
            bw.Write(Random(random, (Math.Max(1, width >> level) + 3) / 4 * ((Math.Max(1, height >> level) + 3) / 4) * block));
        return stream.ToArray();
    }

    public static TPF.Texture Texture(Random random, string name, TPF.TPFPlatform platform)
    {
        var texture = new TPF.Texture(platform) { Name = name };
        var kind = random.Next(Formats.Length);
        var (size, mips) = (new[] { 4, 8, 16, 12 }[random.Next(4)], random.Next(1, 4));
        texture.Format = Formats[kind].format;
        texture.Mipmaps = (byte)mips;
        var dds = Dds(random, kind, size, size, mips);
        if (platform == TPF.TPFPlatform.PC)
        {
            texture.Bytes = dds;
            if (random.Next(4) == 0)
                texture.FloatStruct = new TPF.FloatStruct { Unk00 = random.Next(5), Values = [0.5f, random.Next(100), -1.25f] };
            return texture;
        }
        // Not what a console has, but it is only shown
        texture.Bytes = dds[(kind >= 2 ? 148 : 128)..];
        texture.Header = new TPF.TexHeader { Width = (short)size, Height = (short)size, TextureCount = 1, Unk1 = 0, Unk2 = platform == TPF.TPFPlatform.PS3 ? 0xAAE4 : 0xD, DXGIFormat = (int)Formats[kind].dxgi };
        return texture;
    }

    public static TPF Tpf(Random random, TPF.TPFPlatform platform, byte encoding, params string[] names) => new()
    {
        Platform = platform, Encoding = encoding, Flag2 = 3, Textures = names.Select(name => Texture(random, name, platform)).ToList()
    };

    public static byte[] Png(Random random, int width, int height)
    {
        using var image = new Image<Rgba32>(width, height);
        for (var y = 0; y < height; y++)
            for (var x = 0; x < width; x++)
                image[x, y] = new Rgba32((byte)(x * 13), (byte)(y * 11), (byte)random.Next(256), (byte)(random.Next(3) == 0 ? 128 : 255));
        using var stream = new MemoryStream();
        image.SaveAsPng(stream);
        return stream.ToArray();
    }
}

/// <summary>A container of a project and of its game.</summary>
public sealed record Container(string Path, TPF.TPFPlatform Platform, string Folder, params string[] Tpfs)
{
    public bool IsLoose => Path.EndsWith(".tpf") || Path.EndsWith(".tpf.dcx");
    public bool IsPacked => Path.EndsWith(".tpfbhd");
}

public sealed class Project
{
    public string Name;
    private ProjectType Game;
    private DCXType Compression;
    private Container[] Containers;

    private bool IsOld => Game is ProjectType.DES or ProjectType.DS1 or ProjectType.DS1R;

    public static IEnumerable<Project> Cases()
    {
        const TPF.TPFPlatform pc = TPF.TPFPlatform.PC;
        yield return new()
        {
            Name = "des", Game = ProjectType.DES, Compression = DCXType.DCX_EDGE,
            Containers = [new("/map/m02/shared.tpf.dcx", TPF.TPFPlatform.PS3, "", "shared"), new("/facegen/other.tpf", pc, "", "other")]
        };
        yield return new()
        {
            Name = "ds1r", Game = ProjectType.DS1R, Compression = DCXType.DCX_DFLT_10000_24_9,
            Containers =
            [
                new("/map/m10/m10_0000.tpfbhd", pc, "", "m10_a", "m10_b", "m10_c"), new("/obj/o1000.objbnd.dcx", pc, @"N:\FRPG\data\INTERROOT_win32\obj\o1000\", "o1000", "o1000_1"),
                new("/font/extra.tpf.dcx", pc, "", "extra")
            ]
        };
        yield return new() { Name = "ds1", Game = ProjectType.DS1, Compression = DCXType.None, Containers = [new("/parts/BD_A_1000.partsbnd", pc, @"N:\FRPG\", "BD_A_1000"), new("/menu/menu.tpf", pc, "", "menu")] };
        yield return new() { Name = "bb", Game = ProjectType.BB, Compression = DCXType.DCX_DFLT_10000_44_9, Containers = [new("/chr/c2000.texbnd.dcx", TPF.TPFPlatform.PS4, @"N:\SPRJ\data\", "c2000")] };
        yield return new()
        {
            Name = "er", Game = ProjectType.ER, Compression = DCXType.DCX_DFLT_11000_44_9,
            Containers =
            [
                new("/chr/c2010_h.texbnd.dcx", pc, @"N:\GR\data\INTERROOT_win64\chr\c2010\tex\", "c2010_h", "c2010_other", "am_C2010_H_d"), new("/map/m10/m10_0000.tpfbhd", pc, "", "m10_x", "m10_y", "m10_z", "m10_w"),
                new("/menu/hi/01_common.tpf.dcx", pc, "", "01_common"), new("/menu/low/01_common.tpf.dcx", pc, "", "01_common")
            ]
        };
    }

    private Dictionary<string, byte[]> Build(Container container, bool isProject)
    {
        // The project's is the game's with other content in some places
        var random = new Random(container.Path.Sum(c => c));
        var other = new Random(77);
        var encoding = (byte)(IsOld ? 2 : 1);
        var tpfs = container.Tpfs.Select(name => (name, tpf: Make.Tpf(random, container.Platform, encoding, name, $"{name}_n", "名前", "Mixed"))).ToList();
        if (isProject)
        {
            tpfs[0].tpf.Textures[1] = Make.Texture(other, $"{tpfs[0].name}_N", container.Platform);
            tpfs[0].tpf.Textures.Add(Make.Texture(other, "added", container.Platform));
            if (!container.IsLoose)
                tpfs.Insert(1, ("mine", Make.Tpf(other, container.Platform, encoding, "mine_a")));
        }
        if (container.IsLoose)
            return new() { [container.Path] = tpfs[0].tpf.Write(Compression) };
        var inner = container.IsPacked ? Compression : DCXType.None;
        var dcx = inner == DCXType.None ? "" : ".dcx";
        var files = tpfs.Select((t, i) => new BinderFile(Binder.FileFlags.Flag1, i, $"{container.Folder}{t.name}.tpf{dcx}", t.tpf.Write(inner))).ToList();
        if (!container.IsPacked)
        {
            files.Insert(1, new BinderFile(Binder.FileFlags.Flag1, 40, $"{container.Folder}readme.txt", Encoding.ASCII.GetBytes("text")));
            files.Add(new BinderFile(Binder.FileFlags.Flag1, 41, $"{container.Folder}empty.tpf", Array.Empty<byte>()));
        }
        const Binder.Format format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression;
        if (!container.IsPacked)
            return new() { [container.Path] = IsOld ? new BND3 { Files = files, Version = "07D7R6", Format = format }.Write(Compression) : new BND4 { Files = files, Version = "07D7R6", Format = format }.Write(Compression) };
        byte[] header, data;
        if (IsOld)
            new BXF3 { Files = files, Version = "07D7R6", Format = format }.Write(out header, out data);
        else
            new BXF4 { Files = files, Version = "07D7R6", Format = format }.Write(out header, out data);
        return new() { [container.Path] = header, [container.Path.Replace(".tpfbhd", ".tpfbdt")] = data };
    }

    private static readonly SortedDictionary<string, string> Empty = [];

    private static SortedDictionary<string, string> Read(string folder) => new(Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(folder, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f))), StringComparer.Ordinal);

    public object Run(string temp)
    {
        var project = Path.Join(temp, "project");
        foreach (var isProject in new[] { false, true })
        {
            foreach (var container in Containers)
            {
                // One of them is only in the project, one as in the game
                if (!isProject && container == Containers[^1] && Containers.Length > 2)
                    continue;
                foreach (var (path, data) in Build(container, isProject && container != Containers[1 % Containers.Length] || isProject && Containers.Length < 3))
                {
                    var file = Path.Join(temp, isProject ? "project" : "game", path);
                    Directory.CreateDirectory(Path.GetDirectoryName(file));
                    File.WriteAllBytes(file, data);
                }
            }
        }
        var images = Path.Join(temp, "images");
        Directory.CreateDirectory(images);
        var random = new Random(Name.Sum(c => c));
        File.WriteAllBytes(Path.Join(images, "big.png"), Make.Png(random, 20, 12));
        File.WriteAllBytes(Path.Join(images, "added.png"), Make.Png(random, 8, 8));
        File.WriteAllBytes(Path.Join(images, "small.dds"), Make.Dds(random, 0, 8, 8, 4));
        File.WriteAllBytes(Path.Join(images, "MIXED.dds"), Make.Dds(random, 1, 16, 16, 1));
        File.WriteAllBytes(Path.Join(images, "mixed.png"), Make.Png(random, 4, 4));
        File.WriteAllBytes(Path.Join(images, "broken.png"), [1, 2, 3]);
        var inputs = Read(temp);

        var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = Game, ProjectPath = project, DataPath = Path.Join(temp, "game") } };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);
        entry.Handler.TextureData = new TextureData(entry);
        var bank = entry.Handler.TextureData.PrimaryBank = new TextureBank("Primary", entry, entry.VFS.FS);
        bank.SetupTextures().Wait();
        bank.SetupPackedTextures().Wait();
        typeof(TextureBank).GetMethod("SetupProjectFiles", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(bank, []);

        var opened = new Dictionary<string, (FileDictionaryEntry entry, BinderContents contents)>();
        foreach (var container in Containers)
        {
            var isPacked = container.IsPacked;
            var entries = isPacked ? bank.PackedEntries : bank.Entries;
            var found = entries.Keys.FirstOrDefault(e => e.Path == container.Path) ?? throw new Exception($"{Name}: no {container.Path} among {string.Join(", ", entries.Keys.Select(e => e.Path).Where(p => Containers.Any(c => c.Path.Split((char)47)[^1].Split((char)46)[0] == p.Split((char)47)[^1].Split((char)46)[0])))}");
            if (!(isPacked ? bank.LoadPackedTextureBinder(found) : bank.LoadTextureBinder(found)).Result)
                throw new Exception($"{container.Path} wasn't loaded");
            opened[container.Path] = (found, entries[found]);
        }
        var loaded = opened.ToDictionary(o => o.Key, o => new { Name = o.Value.entry.Filename, IsOwn = bank.IsProjectFile(o.Value.entry), Tpfs = Dump(o.Value.contents), Statuses = Statuses(bank, o.Value.entry, o.Value.contents) });

        var steps = new Steps(entry, opened, images, random).Run();
        var edited = opened.ToDictionary(o => o.Key, o => Dump(o.Value.contents));
        var unsaved = bank.ModifiedContainers().SelectMany(e => e.Value.GetSavePaths(e.Key)).Distinct().Order().ToList();
        var problems = Copies(bank, opened);
        foreach (var (key, contents) in bank.ModifiedContainers().ToList())
        {
            if (!contents.Save(entry, key))
                throw new Exception($"{key.Path} wasn't saved");
        }
        return new
        {
            Game, Files = inputs, Loaded = loaded, Steps = steps, Edited = edited, Unsaved = unsaved, Copies = problems,
            Saved = Read(temp).Where(f => !f.Key.Contains(".prev") && !f.Key.Contains(".smithbox") && inputs.GetValueOrDefault(f.Key) != f.Value).ToDictionary(),
            Statuses = opened.ToDictionary(o => o.Key, o => Statuses(bank, o.Value.entry, o.Value.contents))
        };
    }

    private static object Copies(TextureBank bank, Dictionary<string, (FileDictionaryEntry entry, BinderContents contents)> opened)
    {
        var done = new List<object>();
        foreach (var (path, (entry, contents)) in opened)
        {
            foreach (var name in new[] { "", "a.b", "c2011_h", entry.Filename, "01_COMMON", "o1001" })
            {
                var problem = bank.ValidateCopyAs(entry, name);
                var copy = problem == null ? bank.CopyAs(entry, name)?.Path : null;
                done.Add(new { Container = path, Name = name, Problem = problem, Copy = copy });
            }
        }
        return done;
    }

    private static string Hash(byte[] bytes) => bytes.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    public static string[] Dump(BinderContents contents) => contents.OrderedFiles().SelectMany(file =>
    {
        var tpf = contents.Files[file];
        return tpf.Textures.Select(t => $"  {t.Name}|{t.Format}|{t.Type}|{t.Mipmaps}|{t.Flags1}|{(t.FloatStruct == null ? "-" : $"{t.FloatStruct.Unk00}:{string.Join(",", t.FloatStruct.Values)}")}|{Hash(t.Bytes)}")
            .Prepend($"{file.Name}|{file.ID}|{tpf.Platform}|{tpf.Encoding}|{tpf.Flag2}");
    }).ToArray();

    private static string[] Statuses(TextureBank bank, FileDictionaryEntry entry, BinderContents contents)
    {
        var compares = (IDictionary)typeof(TextureVanillaCompare).GetField("Compares", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(bank.Vanilla);
        VanillaStatus status;
        while ((status = bank.Vanilla.ContainerStatus(entry)) == VanillaStatus.None)
            Thread.Sleep(5);
        // The data of a packed one is compared for itself
        for (var i = 0; i < 100 && status == VanillaStatus.Unchanged && entry.Extension == "tpfbhd"; i++, status = bank.Vanilla.ContainerStatus(entry))
            Thread.Sleep(5);
        string Tpf(BinderFile file) => $"{bank.Vanilla.TpfStatus(entry, contents.Loose, file.Name)}";
        if (status == VanillaStatus.Modified)
        {
            Tpf(contents.OrderedFiles().First());
            while (compares[entry.Path.TrimStart('/')] == null)
                Thread.Sleep(5);
        }
        return contents.OrderedFiles().Select(f => string.Join(" ", contents.Files[f].Textures.Select(t => $"{bank.Vanilla.TextureStatus(entry, contents.Loose, f.Name, t.Name)}").Prepend(Tpf(f)))).Prepend($"{status}").ToArray();
    }
}

/// <summary>Random edits with the commands of the editor, in the way its windows give them.</summary>
public sealed class Steps
{
    private readonly ProjectEntry Entry;
    private readonly Dictionary<string, (FileDictionaryEntry entry, BinderContents contents)> Opened;
    private readonly string Images;
    private readonly Random Random;
    private readonly TexEditorView View;
    private readonly Stack<EditorAction> History = new(), Undone = new();
    private readonly List<object> Done = [];

    public Steps(ProjectEntry entry, Dictionary<string, (FileDictionaryEntry, BinderContents)> opened, string images, Random random)
    {
        (Entry, Opened, Images, Random) = (entry, opened, images, random);
        View = (TexEditorView)RuntimeHelpers.GetUninitializedObject(typeof(TexEditorView));
        View.Editor = (TextureViewerScreen)RuntimeHelpers.GetUninitializedObject(typeof(TextureViewerScreen));
        View.Editor.TextureClipboard = [];
        View.Project = entry;
        View.ActionManager = new ActionManager();
        View.Selection = new TexViewSelection(View, entry);
        View.TextureList = new TexTextureFileList(View, entry);
        View.TextureImport = new TextureImport(View, entry);
        View.Commands = new TpfCommands(View, entry);
    }

    private TPF Tpf => View.Selection.SelectedTpf;

    private object State(BinderContents contents)
    {
        // As the list of textures does it in the next frame
        if (View.Selection.AutoSelectTexture)
        {
            View.Selection.AutoSelectTexture = false;
            View.TextureList.SelectAndLoad(Tpf?.Textures.FirstOrDefault());
        }
        var files = contents.OrderedFiles().ToList();
        return new { Tpfs = Project.Dump(contents), Tpf = files.FindIndex(f => f == View.Selection.SelectedTpfBinderFile), Texture = Tpf?.Textures.IndexOf(View.Selection.SelectedTexture) ?? -1 };
    }

    private void Add(BinderContents contents, Dictionary<string, object> step)
    {
        step["After"] = State(contents);
        Done.Add(step);
    }

    private void Select(BinderContents contents, int tpf, int texture)
    {
        var file = contents.OrderedFiles().ElementAt(tpf);
        View.Selection.SelectTpfFile(file, contents.Files[file]);
        View.TextureList.SelectAndLoad(contents.Files[file].Textures.ElementAtOrDefault(texture));
    }

    private object Call(string name, params object[] arguments) => typeof(TextureImport).GetMethod(name, BindingFlags.Instance | BindingFlags.NonPublic).Invoke(View.TextureImport, arguments);

    private void Import(IEnumerable<object> jobs)
    {
        var type = typeof(TextureImport).GetNestedType("Job", BindingFlags.NonPublic);
        var list = (IList)Activator.CreateInstance(typeof(List<>).MakeGenericType(type));
        foreach (var job in jobs)
            list.Add(job);
        if (list.Count == 0)
            return;
        Call("Start", list, null, null);
        while (View.TextureImport.IsRunning)
            Thread.Sleep(2);
        View.TextureImport.Update();
    }

    private void Forget()
    {
        const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
        var stack = typeof(ActionManager).GetField("_stack", flags).GetValue(View.ActionManager);
        ((Stack<EditorAction>)stack.GetType().GetField("_undo", flags).GetValue(stack)).Pop();
    }

    public List<object> Run()
    {
        foreach (var (path, (entry, contents)) in Opened)
        {
            View.Selection.ResetSelection();
            View.Selection.SelectTextureFile(entry, contents);
            View.ActionManager.Clear();
            for (var i = 0; i < 45; i++)
                Step(path, contents);
        }
        return Done;
    }

    private void Step(string path, BinderContents contents)
    {
        var files = contents.OrderedFiles().ToList();
        var step = new Dictionary<string, object> { ["Container"] = path };
        if (files.Count > 0 && (Tpf == null || Random.Next(3) == 0))
        {
            var tpf = Random.Next(files.Count);
            var texture = Random.Next(contents.Files[files[tpf]].Textures.Count);
            Select(contents, tpf, texture);
        }
        var selected = files.FindIndex(f => f == View.Selection.SelectedTpfBinderFile);
        (step["Tpf"], step["Texture"]) = (selected, Tpf?.Textures.IndexOf(View.Selection.SelectedTexture) ?? -1);
        var (file, tex) = (View.Selection.SelectedTpfBinderFile, View.Selection.SelectedTexture);
        var target = View.GetEditTarget();
        var (count, dump) = (View.ActionManager.UndoCount, Project.Dump(contents));
        void As(string name, params (string, object)[] more)
        {
            step["Do"] = name;
            foreach (var (key, value) in more)
                step[key] = value;
        }
        switch (View.ActionManager.CanRedo() && Random.Next(3) == 0 ? 2 : Random.Next(17))
        {
            case 0 or 1 when View.ActionManager.CanUndo():
                As("undo");
                View.ActionManager.UndoAction();
                break;
            case 2 or 14 or 15 when View.ActionManager.CanRedo():
                As("redo");
                View.ActionManager.RedoAction();
                break;
            case 3:
                As("add-empty");
                View.Commands.AddEmptyTpf();
                break;
            case 4 when file != null:
                As("duplicate-tpf");
                View.Commands.DuplicateTpf(file);
                break;
            case 5 when file != null:
                As("delete-tpf");
                View.Commands.DeleteTpf(file);
                break;
            case 6 when file != null && View.GetEditableContainer() != null:
                var name = new[] { "new_name", "c2010_h", "Mine", "a.b", "" }[Random.Next(5)];
                var (folder, stem, extensions) = TpfCommands.SplitName(file.Name);
                var problem = name == stem ? null : TpfCommands.ValidateTpfStem(contents, name, file);
                As("rename-tpf", ("Name", name), ("Problem", problem));
                if (problem == null && name != stem)
                    View.ActionManager.ExecuteAction(new TpfRenameAction(View, contents, file, $"{folder}{name}{extensions}"));
                break;
            case 7 or 8 when tex != null:
                As("duplicate");
                View.TextureList.Duplicate(target, tex);
                break;
            case 9 when tex != null:
                As("delete");
                View.TextureList.Delete(target, tex);
                break;
            case 10 when tex != null:
                As("copy");
                View.Commands.CopyTexture(Tpf, tex);
                break;
            case 11 or 12 when Tpf != null:
                As("paste");
                View.Commands.PasteTextures();
                break;
            case 13 when tex != null && target != null:
                var (before, field) = (TextureState.Capture(tex), Random.Next(tex.FloatStruct == null ? 3 : 5));
                var after = before.Clone();
                var text = new[] { new[] { "renamed", " spaced ", "名前" }[Random.Next(3)], $"{Random.Next(256)}", new[] { "1", "128", "0" }[Random.Next(3)], $"{Random.Next(-5, 5)}", "2.5" }[field];
                As("set", ("Path", new[] { "Name", "Format", "Flags1", "FloatStruct.Unk00", "FloatStruct.Values[1]" }[field]), ("Text", text));
                switch (field)
                {
                    case 0: after.Name = text.Trim(); break;
                    case 1: after.Format = byte.Parse(text); break;
                    case 2: after.Flags1 = byte.Parse(text); break;
                    case 3: after.FloatStructUnk00 = int.Parse(text); break;
                    default: after.FloatStructValues[1] = 2.5f; break;
                }
                // The editor makes no step of an edit that changes nothing
                if ((before.Name, before.Format, before.Flags1, before.FloatStructUnk00) != (after.Name, after.Format, after.Flags1, after.FloatStructUnk00) || field == 4 && before.FloatStructValues[1] != 2.5f)
                    View.ActionManager.ExecuteAction(new TextureChangeAction(View, target, tex, before, after));
                break;
            default:
                if (target == null)
                    return;
                var settings = CFG.Current.TextureViewer;
                // No BC7 or BC6H, which another encoder writes differently
                (settings.TextureViewerImport_Format, settings.TextureViewerImport_MipMode, settings.TextureViewerImport_MatchSize) = (new[] { 28, 71, 77, 80, 29 }[Random.Next(5)], Random.Next(3), Random.Next(2) == 0);
                var options = ("Options", (object)new[] { settings.TextureViewerImport_Format, settings.TextureViewerImport_MipMode, settings.TextureViewerImport_MatchSize ? 1 : 0 });
                var images = new[] { "big.png", "added.png", "small.dds", "broken.png" }.Select(f => Path.Join(Images, f)).ToArray();
                var image = images[Random.Next(images.Length)];
                var kind = Random.Next(3);
                if (kind == 0 && tex != null)
                {
                    As("import-replace", options, ("Files", new[] { Path.GetFileName(image) }));
                    Import([Call("MakeReplaceJob", target, tex, image)]);
                }
                else if (kind == 1)
                {
                    As("import-folder", options);
                    var found = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase) { ["big"] = images[0], ["added"] = images[1], ["small"] = images[2], ["broken"] = images[3], ["mixed"] = Path.Join(Images, "MIXED.dds") };
                    Import(Tpf.Textures.Where(t => found.ContainsKey(t.Name)).Select(t => Call("MakeReplaceJob", target, t, found[t.Name])).ToList());
                }
                else
                {
                    var added = images.Take(Random.Next(1, 5)).ToArray();
                    As("import-add", options, ("Files", added.Select(Path.GetFileName).ToArray()));
                    var reference = tex ?? Tpf.Textures.FirstOrDefault();
                    var index = reference != null ? Tpf.Textures.IndexOf(reference) + 1 : Tpf.Textures.Count;
                    Import(added.Select(f => Call("MakeAddJob", target, reference, f, index++)).ToList());
                }
                break;
        }
        // An import that changes nothing is a step of C# only
        if (View.ActionManager.UndoCount > count && $"{step.GetValueOrDefault("Do")}".StartsWith("import") && Project.Dump(contents).SequenceEqual(dump))
            Forget();
        else if (step.ContainsKey("Do"))
            Add(contents, step);
    }
}
