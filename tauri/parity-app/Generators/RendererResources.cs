using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Threading.Tasks.Dataflow;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Renderer;

namespace Smithbox.Parity.RendererResourcesFixtures;

/// <summary>
/// What is in a pool after containers were loaded into it, by the code that reads containers and the rules of ResourcePool, and which
/// containers are loaded for missing textures. Then what files are by their names, the memory profiles and the size of a job.
/// </summary>
/// <remarks>
/// The models, textures and the rest aren't parsed, which needs a graphics card. The jobs get stages that write down what they are
/// handed instead, and the pools get empty resources. The order in which ResourcePool.Load does things is repeated here.
/// </remarks>
public sealed class RendererResources : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance;

    private static readonly JsonSerializerOptions Compact = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private static readonly Assembly Program = typeof(ResourcePool).Assembly;

    private Fixtures _fixtures;

    private string _temp;

    private int _made;

    private static T Blank<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));

    private static Type Internal(string name) => Program.GetType($"StudioCore.Renderer.{name}", true);

    private static T Field<T>(object of, string name) => (T)of.GetType().GetField(name, Hidden).GetValue(of);

    private static object Call(object of, string name, params object[] arguments)
    {
        try
        {
            return of.GetType().GetMethod(name, Hidden).Invoke(of, arguments);
        }
        catch (TargetInvocationException e)
        {
            throw e.InnerException;
        }
    }

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        _fixtures = fixtures;

        // An earlier build of the application (-p:AppBinaries) brings its libraries, but doesn't say where they are
        var natives = Path.Join(AppContext.BaseDirectory, "runtimes", RuntimeInformation.RuntimeIdentifier, "native");
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(natives, $"lib{name}.so"), out var library) ? library : 0;

        // The application reads its assets beside the program
        var project = typeof(RendererResources).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data"));
        var assets = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(assets))
            Directory.CreateSymbolicLink(assets, Path.Join(data, "Assets"));
        Environment.CurrentDirectory = data;
        CFG.Current = new CFG();
        // Texts are only for the log
        Startup.Current = new Startup { SetProgramLanguage = true, Program_Language = "Test Language" };
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(_ => { });
        StudioCore.Smithbox.Orchestrator = Blank<ProjectOrchestrator>();

        Classes();
        Profiles();
        Estimates();
        _temp = Directory.CreateTempSubdirectory("RendererResources").FullName;
        try
        {
            Pools();
            Missing();
        }
        finally
        {
            Directory.Delete(_temp, true);
        }
    }

    private void Lines(string name, IEnumerable<object> lines) =>
        _fixtures.Bytes($"resources/{name}.jsonl", Encoding.UTF8.GetBytes(string.Concat(lines.Select(l => JsonSerializer.Serialize(l, Compact) + "\n"))));

    ///------------------------------------------------------------
    /// ResourceClassifier
    ///------------------------------------------------------------
    /// <summary>For each name what container it is, and what resource for each set of wanted kinds: one letter for each of the 32</summary>
    private void Classes()
    {
        string[] names =
        [
            "a.tpf", "A.TPF.DCX", "a.tpf.dcx.dcx", "tpf", ".tpf", "a.chrbnd", "a.CHRBND.dcx", "bnd", "a.bnd.bak", "a.hkxbhd", "a.tpfBHD.dcx", "bhd", "a.hkxbdt", "a.flver", "a.FLV", "a.flver.dcx", "flver", ".flver",
            "a.flver2", "a.nvm", "a.NVM.DCX", "a.hkx", "a.HKX.dcx", ".hkx", "hkx", "x.bnd/a.hkx", "x\\a.tpf", "a.flver/", "a.tpf\\", "", ".dcx", "a.dcx", "İ.FLVER", "a.hKx", "a.HKX"
        ];
        string[] containers =
        [
            "", "chr/c1000.chrbnd.dcx", "map/m10/m10.nvmhktbnd.dcx", "map/m10/m10.NVVHKTBND.dcx", "map/nav/x.bnd", "nav/x.bnd", "map\\NAV\\x.bnd", "map/navigation.bnd", "map/m10/h10.hkxbhd", "map/m10/h10.HKXBND",
            "map/hit/x.bnd", "MAP\\HIT_lo\\x.bnd", "hit/x.bnd", "map/connect/x.bnd", "map/nav/h.hkxbhd", "map/navİ/x.bnd"
        ];
        var classifier = Internal("ResourceClassifier");
        var letters = new[] { "-", "M", "C", "N", "H" };
        string Kinds(string name, string container, bool loose) => string.Concat(Enumerable.Range(0, 32).Select(types =>
            letters[(int)classifier.GetMethod("Classify").Invoke(null, [name, container, loose, (ResourceType)types])]));
        Lines("classes", names.Select(name => new
        {
            Name = name,
            Container = classifier.GetMethod("DetectContainer").Invoke(null, [name]).ToString(),
            Kinds = containers.SelectMany(c => new[] { false, true }.Select(loose => (c, loose, Kinds: Kinds(name, c, loose))))
                .GroupBy(k => k.Kinds).ToDictionary(g => g.Key, g => g.Select(k => (k.loose ? "loose:" : "") + k.c))
        }));
    }

    ///------------------------------------------------------------
    /// LoadMemoryBudget and ResourceJob
    ///------------------------------------------------------------
    private void Profiles()
    {
        var settings = RenderSettings.Viewport;
        var cores = Environment.ProcessorCount;
        var lines = new List<object>();
        for (var profile = -1; profile < 6; profile++)
        foreach (var number in new[] { -1, 0, 1, 3, 4096 })
        {
            (settings.Viewport_Load_Memory_Profile, settings.Viewport_Load_Memory_Budget_MB, settings.Viewport_Load_Container_Readers) = (profile, number, number);
            // Not the number of the cores of this machine
            var readers = LoadMemoryBudget.ContainerReaders;
            var text = profile switch
            {
                1 when readers == Math.Max(2, cores / 2) => "half",
                2 when readers == Math.Max(2, cores) => "all",
                _ => readers.ToString()
            };
            lines.Add(new { Profile = profile, Number = number, Budget = LoadMemoryBudget.BudgetBytes, Readers = text });
        }
        Lines("profiles", lines);
        (settings.Viewport_Load_Memory_Profile, settings.Viewport_Load_Container_Readers) = (3, 0);
    }

    private void Estimates()
    {
        void Set(ResourceJob job, string name, int value) => typeof(ResourceJob).GetField(name, Hidden).SetValue(job, value);
        var lines = new List<object>();
        foreach (var containers in new[] { 1, 2, 3, 7, 100 })
        foreach (var read in new[] { 0, 1, 2, 3, 6, 7, 99, 100 }.Where(r => r <= containers))
        foreach (var found in new[] { 0, 1, 2, 5, 1000, 100_000_000 })
        {
            var job = Blank<ResourceJob>();
            Set(job, "_courseSize", containers);
            Set(job, "_containersRead", read);
            Set(job, "TotalSize", found);
            // The program multiplies as whole numbers of 64 bits and takes the lower half, which is wrong from 2^31 on
            if ((long)found * containers / Math.Max(read, 1) <= int.MaxValue)
                lines.Add(new { Found = found, Containers = containers, Read = read, Estimate = job.GetEstimateTaskSize(), IsEstimate = job.IsEstimating });
        }
        Lines("estimates", lines);
    }

    ///------------------------------------------------------------
    /// Projects
    ///------------------------------------------------------------
    private string Folder(IEnumerable<(string Path, byte[] Bytes)> files)
    {
        var root = Path.Join(_temp, $"{_made++}");
        Directory.CreateDirectory(root);
        foreach (var (file, bytes) in files)
        {
            var path = Path.Join(root, file);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllBytes(path, bytes);
        }
        return root;
    }

    /// <summary>Opens a project with these files, for the loads too</summary>
    private ProjectEntry Open(ProjectType game, IEnumerable<(string, byte[])> projectFiles, IEnumerable<(string, byte[])> gameFiles)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game, ProjectPath = Folder(projectFiles), DataPath = Folder(gameFiles) } };
        project.VFS = new ProjectVFS(project);
        project.VFS.Initialize();
        StudioCore.Smithbox.Orchestrator.SelectedProject = project;
        return project;
    }

    /// <summary>A pool that the program doesn't know of</summary>
    private static ResourcePool Pool()
    {
        var pool = new ResourcePool("test");
        typeof(ResourceManager).GetMethod("UnregisterPool", Hidden).Invoke(null, [pool]);
        return pool;
    }

    /// <summary>A resource with nothing in it, which gives nothing back when it goes</summary>
    private static IResource Empty(Type type)
    {
        var resource = RuntimeHelpers.GetUninitializedObject(type);
        GC.SuppressFinalize(resource);
        type.GetField("disposedValue", Hidden).SetValue(resource, true);
        return (IResource)resource;
    }

    ///------------------------------------------------------------
    /// ContainerLoadAction and ResourcePool
    ///------------------------------------------------------------
    /// <summary>Takes what a job is to make resources of</summary>
    private sealed class Stage(Type type, List<Taken> taken) : IResourceLoadPipeline
    {
        public ITargetBlock<LoadByteResourceRequest> LoadByteResourceBlock { get; } =
            new Target<LoadByteResourceRequest>(r => taken.Add(new(type, r.Context, r.AccessLevel, r.Data)));

        public ITargetBlock<LoadFileResourceRequest> LoadFileResourceRequest { get; } =
            new Target<LoadFileResourceRequest>(r => taken.Add(new(type, r.Context, r.AccessLevel,
                (Memory<byte>)StudioCore.Smithbox.Orchestrator.SelectedProject.VFS.FS.ReadFile(r.File))));

        public ITargetBlock<LoadTPFTextureResourceRequest> LoadTPFTextureResourceRequest { get; } =
            new Target<LoadTPFTextureResourceRequest>(r => taken.Add(new(type, r.Context, r.AccessLevel, default)));
    }

    private sealed record Taken(Type Type, ResourceLoadContext Context, AccessLevel Access, Memory<byte> Data);

    /// <summary>At once, on the thread that posts</summary>
    private sealed class Target<T>(Action<T> take) : ITargetBlock<T>
    {
        public Task Completion => Task.CompletedTask;

        public void Complete() { }

        public void Fault(Exception exception) { }

        public DataflowMessageStatus OfferMessage(DataflowMessageHeader header, T value, ISourceBlock<T> source, bool consume)
        {
            take(value);
            return DataflowMessageStatus.Accepted;
        }
    }

    private static readonly Dictionary<string, Type> Stages = new()
    {
        ["FlverLoadPipeline"] = typeof(FlverResource), ["HavokCollisionLoadPipeline"] = typeof(HavokCollisionResource), ["NVMNavmeshLoadPipeline"] = typeof(NVMNavmeshResource),
        ["HavokNavmeshLoadPipeline"] = typeof(HavokNavmeshResource), ["TPFTextureLoadPipeline"] = typeof(TextureResource)
    };

    private static readonly Dictionary<Type, string> KindNames = new()
    {
        [typeof(FlverResource)] = "Model", [typeof(HavokCollisionResource)] = "Collision", [typeof(NVMNavmeshResource)] = "Navmesh", [typeof(HavokNavmeshResource)] = "HavokNavmesh", [typeof(TextureResource)] = "Texture"
    };

    private static readonly (string Name, ResourceType Type)[] Kinds =
        [("Model", ResourceType.Flver), ("Texture", ResourceType.Texture), ("Collision", ResourceType.CollisionHKX), ("Navmesh", ResourceType.Navmesh), ("HavokNavmesh", ResourceType.NavmeshHKX)];

    /// <summary>What is done to a pool. Only: null for all. Release: the names that give way before the load</summary>
    private sealed record Step(string Origin, string[] Containers, string[] Kinds, string[] Only, bool Full, bool Reload, string[] Release);

    /// <summary>ResourcePool.Load for one that has nothing to do at the time. Texts are noted for the state</summary>
    private static void Load(ResourcePool pool, Step step, string outside, Dictionary<string, byte[]> memory, Dictionary<ResourceLoadContext, string> texts)
    {
        var options = new LoadOptions
        {
            Types = step.Kinds == null ? ResourceType.All : Kinds.Where(k => step.Kinds.Contains(k.Name)).Aggregate((ResourceType)0, (all, k) => all | k.Type),
            OnlyNames = step.Only, Reload = step.Reload, AccessLevel = step.Full ? AccessLevel.AccessFull : AccessLevel.AccessGPUOptimizedOnly
        };
        if (step.Release != null)
            pool.ReleasePriority(pool.Handles.Where(h => step.Release.Contains(h.Name)).ToArray());

        var taken = new List<Taken>();
        var job = Blank<ResourceJob>();
        foreach (var (name, type) in Stages)
            typeof(ResourceJob).GetField($"<{name}>k__BackingField", Hidden).SetValue(job, new Stage(type, taken));
        var originType = Internal("ContainerOrigin");
        foreach (var container in step.Containers)
        {
            var path = step.Origin switch
            {
                "External" => Path.Join(outside, container),
                // In the program one with the name of a file takes that one's place in the order
                "Memory" => $"memory/{container}",
                _ => container
            };
            var key = (string)typeof(ResourcePool).GetMethod("ContainerKey", Hidden).Invoke(null, [path]);
            var origin = Enum.Parse(originType, step.Origin);
            if (!options.Reload && step.Origin != "Memory" && (bool)Call(pool, "IsCoveredByCompletedLoad", key, options))
                continue;
            Action<bool> finished = success => Call(pool, "OnContainerFinished", key, options, origin, success);
            Memory<byte> bytes = step.Origin == "Memory" ? memory[container] : default;
            var action = Activator.CreateInstance(Internal("ContainerLoadAction"), Hidden, null, [pool, path, origin, bytes, options, Call(pool, "GetSequence", key), finished], null);
            Call(action, "Run", job);
        }
        foreach (var one in taken)
        {
            texts[one.Context] = Text(one.Data) + (one.Type == typeof(HavokCollisionResource) && one.Context.Compendium is { } types ? $"+{Text(Field<Memory<byte>>(types, "_bytes"))}" : "");
            Call(pool, "Register", one.Context, Empty(one.Type), one.Access);
        }
    }

    private static string Text(Memory<byte> bytes) => Encoding.UTF8.GetString((DCX.Is(bytes) ? DCX.Decompress(bytes) : bytes).Span);

    /// <summary>All that is loaded, then the containers that are there in full</summary>
    private static string[] State(ResourcePool pool, string outside, string[] containers, Dictionary<ResourceLoadContext, string> texts)
    {
        string Short(string path) => path.Replace(outside, "outside").TrimStart('/');
        return pool.Handles.Where(h => h.IsLoaded())
            .Select(h => $"{KindNames[h.ResourceType]} {h.Name}: {h.Source.Order:x} {Short(h.Source.EntryPath)} in {Short(h.Source.ContainerPath)}, {(h.AccessLevel == AccessLevel.AccessFull ? "full" : "drawing")}, {texts[h.Source]}")
            .Order(StringComparer.Ordinal)
            .Concat(containers.SelectMany(c => new[] { c, Path.Join(outside, c) }).Where(pool.IsContainerLoaded).Select(Short).Order(StringComparer.Ordinal)).ToArray();
    }

    private static byte[] Bytes(string text) => Encoding.UTF8.GetBytes(text);

    /// <summary>With textures of 4 x 4 pixels</summary>
    private static byte[] Pack(params string[] names)
    {
        var dds = new DDS
        {
            dwFlags = DDS.HEADER_FLAGS_TEXTURE, dwWidth = 4, dwHeight = 4, dwMipMapCount = 1, dwCaps = DDS.DDSCAPS.TEXTURE,
            ddspf = new DDS.PIXELFORMAT { dwFlags = DDS.DDPF.RGB | DDS.DDPF.ALPHAPIXELS, dwRGBBitCount = 32, dwRBitMask = 0xFF0000, dwGBitMask = 0xFF00, dwBBitMask = 0xFF, dwABitMask = 0xFF000000 }
        };
        var tpf = new TPF();
        tpf.Textures.AddRange(names.Select(n => new TPF.Texture(n, 0, 0, dds.Write(new byte[64]), TPF.TPFPlatform.PC)));
        return tpf.Write();
    }

    private static byte[] Zip(byte[] bytes) => DCX.Compress(bytes, DCX.Type.DCX_DFLT_10000_44_9);

    private static List<BinderFile> Entries((string Name, byte[] Bytes)[] files) =>
        files.Select((f, i) => new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, i, f.Name, f.Bytes)).ToList();

    private static byte[] Bind(bool old, params (string, byte[])[] files) => old ? new BND3 { Files = Entries(files) }.Write() : new BND4 { Files = Entries(files) }.Write();

    private static (byte[] Header, byte[] Data) Split(bool old, params (string, byte[])[] files)
    {
        byte[] header, data;
        if (old)
            new BXF3 { Files = Entries(files) }.Write(out header, out data);
        else
            new BXF4 { Files = Entries(files) }.Write(out header, out data);
        return (header, data);
    }

    private static List<(string Path, byte[] Bytes)> Files(bool old)
    {
        var files = new List<(string, byte[])>();
        void Add(string path, byte[] bytes) => files.Add((path, bytes));
        void AddSplit(string header, string data, (byte[] Header, byte[] Data) split)
        {
            Add(header, split.Header);
            Add(data, split.Data);
        }

        var deepest = Bind(old, ("six.flver", Bytes("six")));
        foreach (var name in new[] { "five", "four", "three", "two", "one" })
            deepest = Bind(old, ($"{name}.flver", Bytes(name)), ($"in_{name}.partsbnd", deepest), ($"after_{name}.tpf", Pack($"after_{name}")));
        Add("deep.partsbnd", deepest);

        Add("chr/c1000.chrbnd.dcx", Zip(Bind(old,
            (@"N:\GR\data\c1000.flver", Bytes("c1000")), ("c1000.FLV", Bytes("later")), (@"tex\C1000.tpf.dcx", Zip(Pack("c1000_a", "C1000_B.tga", "c1000_a.dds", ""))), ("c1000.hkx", Bytes("skeleton")),
            (@"folder\", Bytes("nameless")), ("", Bytes("nameless")), ("bad.tpf", Bytes("no textures")), ("bad.partsbnd", Bytes("no binder")), ("inner.anibnd.dcx", Zip(Bind(old, ("c1000.flver", Bytes("inner")), ("c1001.flver.dcx", Zip(Bytes("c1001")))))),
            ("c1000.nvm", Bytes("nvm")), ("readme.txt", Bytes("text")), ("c1002.flver", Bytes("c1002")))));
        Add("chr/c1001.chrbnd", Bind(old, ("c1002.flver", Bytes("other")), ("c1001.flver", Bytes("other")), ("x.tpf", Pack("c1001_a", "c1000_a"))));

        // Textures in a file beside the binder that says what they are called
        var beside = Split(old, ("a.tpf", Pack("beside_a")), ("b.tpf.dcx", Zip(Pack("beside_b", "c1000_b"))));
        Add("chr/c2000.chrbnd.dcx", Zip(Bind(old, ("c2000.chrtpfbhd", beside.Header), ("c2000.flver", Bytes("c2000")), ("none.chrtpfbhd", beside.Header))));
        Add("chr/c2000.chrtpfbdt", beside.Data);

        AddSplit("map/m10/h10.hkxbhd", "map/m10/h10.hkxbdt", Split(old, ("h1.hkx.dcx", Zip(Bytes("h1"))), ("h2.hkx", Bytes("h2")), ("m10.Compendium.dcx", Zip(Bytes("types")))));
        AddSplit("map/m10/l10.hkxbhd", "map/m10/l10.hkxbdt", Split(old, ("h1.hkx", Bytes("low")), ("h3.hkx", Bytes("low"))));
        AddSplit("map/m10.tpfbhd", "map/m10.tpfbdt", Split(old, ("m10_1.tpf", Pack("m10_1")), ("m10_2.tpf", Pack("m10_2", "c1001_a"))));
        AddSplit("map/odd.tpfbhd.dcx", "map/odd.tpfbdt.dcx", Split(old, ("odd.tpf", Pack("odd"))));
        Add("map/half.tpfbhd", beside.Header);
        Add("map/m10/m10.nvmhktbnd.dcx", Zip(Bind(old, ("n1.hkx", Bytes("n1")), ("h1.hkx", Bytes("mesh")), ("n1.nvm", Bytes("old")))));

        Add("one.tpf.dcx", Zip(Pack("one", "c1000_a", "m10_1")));
        Add("loose/c1000.flver.dcx", Zip(Bytes("loose")));
        Add("loose/h3.hkx", Bytes("loose"));
        Add("loose/nav/h3.hkx.dcx", Zip(Bytes("way")));
        Add("loose/n1.nvm.dcx", Zip(Bytes("nvm")));
        Add("readme.txt", Bytes("text"));
        return files;
    }

    private void Pools()
    {
        var all = new List<string>();
        foreach (var game in new[] { ProjectType.DS1, ProjectType.ER })
        {
            var files = Files(game is not ProjectType.ER);
            var project = Open(game, files.Where((_, i) => i % 3 == 0), files.Where((_, i) => i % 3 != 0));
            // For what is outside of the project, and what is only in memory
            var outside = Folder(files);
            var memory = files.ToDictionary(f => f.Path, f => f.Bytes);
            var containers = files.Select(f => f.Path).Where(p => !p.Contains("bdt")).Append("missing.chrbnd").Append("missing.flver").ToArray();
            if (game is ProjectType.DS1)
                _fixtures.Bytes("resources/old_files.bnd", Bind(true, files.ToArray()));
            else if (game is ProjectType.ER)
                _fixtures.Bytes("resources/files.bnd", Bind(false, files.ToArray()));

            // Each container by itself, from each place, then many steps at random
            var lines = new List<object>();
            void Case(Step[] steps, bool isShort)
            {
                var pool = Pool();
                var texts = new Dictionary<ResourceLoadContext, string>();
                var states = steps.Select(step =>
                {
                    Load(pool, step, outside, memory, texts);
                    return State(pool, outside, containers, texts);
                }).ToArray();
                lines.Add(isShort ? new { Steps = steps, Digests = states.Select(Digest) } : new { Steps = steps, States = states });
            }
            foreach (var container in containers)
            foreach (var origin in new[] { "Vfs", "External", "Memory" })
            {
                if (origin != "Memory" || memory.ContainsKey(container))
                    Case([new(origin, [container], null, null, false, false, null)], false);
            }
            foreach (var (kind, _) in Kinds)
                Case([new("Vfs", containers, [kind], null, false, false, null)], false);
            var random = new Random(1);
            string[] names = ["c1000", "c1001", "C1002.flver", "c2000", "c1000_a", "c1000_b", "c1001_a", "beside_b", "h1", "h3", "n1", "one", "m10_1", "nothing"];
            for (var i = 0; i < 150; i++)
            {
                // Not less access than before, see "Different from the C#" in the report
                var full = false;
                Case(Enumerable.Range(0, random.Next(2, 9)).Select(_ =>
                {
                    full |= random.Next(6) == 0;
                    string[] Some(string[] of, int many) => of.Where(_ => random.Next(of.Length) < many).ToArray();
                    var origin = random.Next(8) switch { 0 => "External", 1 => "Memory", _ => "Vfs" };
                    var list = Some(containers, 4).Where(c => origin != "Memory" || memory.ContainsKey(c)).ToArray();
                    random.Shuffle(list);
                    return new Step(origin, list, random.Next(3) == 0 ? Some(Kinds.Select(k => k.Name).ToArray(), 3) : null, random.Next(4) == 0 ? Some(names, 5) : null,
                        full, random.Next(4) == 0, random.Next(4) == 0 ? Some(names, 5) : null);
                }).ToArray(), true);
            }
            all.Add(JsonSerializer.Serialize(lines, Compact));
            if (game is ProjectType.ER)
                Lines("pool", lines);
            project.VFS.Dispose();
        }
        if (all[0] != all[1])
            throw new InvalidOperationException("The older binders are read differently");
    }

    /// <summary>FNV-1a over the lines</summary>
    private static string Digest(string[] lines)
    {
        var hash = 0xcbf29ce484222325;
        foreach (var b in Encoding.UTF8.GetBytes(string.Concat(lines.Select(l => l + "\n"))))
            hash = unchecked((hash ^ b) * 0x100000001b3);
        return $"{lines.Length} {hash:x16}";
    }

    ///------------------------------------------------------------
    /// ResourceFallbacks
    ///------------------------------------------------------------
    /// <summary>What a search comes to: the textures to replace, those that a rule names a container for, and all containers in their order</summary>
    private sealed record Found(string[] Better, string[] ByRule, string[] Containers, int Count);

    /// <summary>Before each search these containers are there in full, and these textures have come</summary>
    private sealed record Search(string[] Complete, string[] Arrived, Found Found);

    /// <remarks>The containers are empty files. They can't be read, so none brings anything unless the test says so.</remarks>
    private void Missing()
    {
        var lines = new List<object>();
        foreach (var game in new[] { ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.DS2S, ProjectType.BB, ProjectType.SDT, ProjectType.ER, ProjectType.AC6, ProjectType.NR })
        {
            var index = TextureNameIndex.Get(game);
            var known = index?.Textures.Keys.Select(n => n.ToLowerInvariant()).Order(StringComparer.Ordinal).ToArray() ?? [];
            string[] Holders(string name) => index?.Find(name).Select(c => c.Path).ToArray() ?? [];
            var effects = known.Where(n => n.Length > 5 && n[0] == 's' && n[1..6].All(char.IsAsciiDigit)).ToArray();
            if (effects.Length > 0)
                lines.Add(Run(game, effects.SelectMany(Holders).Select(p => p.TrimStart('/')).Distinct().Order(StringComparer.Ordinal).ToArray(), [], (true, true, true), effects, effects.ToDictionary(e => e, _ => "chr/c0000.chrbnd"), new Random(1), 1));

            var random = new Random(2);
            foreach (var rules in new[] { (true, true, true), (true, true, true), (false, true, true), (true, false, true), (true, true, false) })
            {
                string[] made = ["c1000_a", "c1000_b", "c2029_body", "c2029", "c20", "c202x_a", "xc2029_a", "aet001_002_a", "aet001_002_b", "aet003_004_a", "aet00", "aet001_002", "xaet001_002", "m10_wall", "s1234", "nothing"];
                var names = known.Where(n => Holders(n).Length > 1).Concat(effects).Distinct().ToArray();
                random.Shuffle(names);
                names = names[..Math.Min(names.Length, 25)].Concat(made).Distinct().ToArray();
                var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
                project.VFS = new ProjectVFS(project);
                var places = names.SelectMany(Holders)
                    .Concat(new[] { "chr/c1000/tex", "chr/c2029/tex", "aet/aet001_002/tex", "aet/aet003_004/tex" }.Select(p => PathBuilder.GetRelativePath(project, p)).Where(p => !string.IsNullOrEmpty(p)))
                    .Concat(names.SelectMany(n => new[] { $"map/tx/{n}.tpf" }.Concat(n.Length >= 5 ? [$"chr/{n[..5]}/{n}.tpf"] : [])).Where(_ => game is ProjectType.DS1))
                    .Select(p => p.TrimStart('/')).Where(p => p != "").Distinct(StringComparer.OrdinalIgnoreCase).Order(StringComparer.Ordinal).Where(_ => random.Next(4) > 0).ToArray();
                // Those of the maps are only looked for in the game there
                var isOurs = places.ToDictionary(p => p, p => random.Next(3) == 0 && !p.StartsWith("map/tx"));
                var loaded = names.Where(_ => random.Next(4) == 0).ToDictionary(n => n, n => random.Next(5) == 0 && Holders(n).Length > 0 ? Holders(n)[0] : "chr/c0000.chrbnd");
                lines.Add(Run(game, places.Where(p => !isOurs[p]).ToArray(), places.Where(p => isOurs[p]).ToArray(), rules, names, loaded, random, 5));
            }
        }
        Lines("missing", lines);
    }

    private object Run(ProjectType game, string[] gameFiles, string[] projectFiles, (bool Maps, bool Objects, bool Characters) rules, string[] names, Dictionary<string, string> loaded, Random random, int times)
    {
        var project = Open(game, projectFiles.Select(f => (f, Array.Empty<byte>())), gameFiles.Select(f => (f, Array.Empty<byte>())));
        var settings = CFG.Current.MapEditor;
        (settings.MapEditor_TextureLoad_MapPieces, settings.MapEditor_TextureLoad_Objects, settings.MapEditor_TextureLoad_Characters) = rules;
        var pool = Pool();
        var completed = Field<Dictionary<string, (ResourceType, AccessLevel)>>(pool, "_completed");
        var sequences = Field<Dictionary<string, int>>(pool, "_containerSequence");
        var entries = pool.GetType().GetField("_entries", Hidden).GetValue(pool);
        var allRules = Internal("ResourceFallbacks").GetField("_ruleTried", Hidden).GetValue(null);
        string Short(string path) => path.Replace('\\', '/').Replace(project.Descriptor.ProjectPath.ToLowerInvariant().TrimStart('/'), "").Replace(project.Descriptor.DataPath.ToLowerInvariant().TrimStart('/'), "").TrimStart('/');
        string Full(string path) => path.EndsWith(".tpf") && game is ProjectType.DS1 && (path.StartsWith("map/tx/") || path.Count(c => c == '/') == 2 && path.StartsWith("chr/"))
            ? Path.Join(projectFiles.Contains(path) ? project.Descriptor.ProjectPath : project.Descriptor.DataPath, path)
            : path;
        void Arrive(string name, string container) =>
            Call(pool, "Register", new ResourceLoadContext(pool, name, container, 0), Empty(typeof(TextureResource)), AccessLevel.AccessGPUOptimizedOnly);
        long Order(IResourceHandle handle)
        {
            var entry = entries.GetType().GetProperty("Item").GetValue(entries, [(handle.Name, handle.ResourceType)]);
            return Field<long>(entry, "Order");
        }
        HashSet<string> Tried()
        {
            object[] arguments = [pool, null];
            var found = (bool)allRules.GetType().GetMethod("TryGetValue").Invoke(allRules, arguments);
            return found ? ((HashSet<string>)arguments[1]).ToHashSet() : [];
        }

        foreach (var name in names)
        {
            pool.Find<TextureResource>(name);
            if (loaded.TryGetValue(name, out var container))
                Arrive(name, container);
        }
        var searches = new List<Search>();
        for (var i = 0; i < times; i++)
        {
            string[] complete = [], arrived = [];
            if (i > 0)
            {
                complete = gameFiles.Concat(projectFiles).Where(_ => random.Next(15) == 0).ToArray();
                arrived = pool.Handles.Where(h => !h.IsLoaded() && random.Next(8) == 0).Select(h => h.Name).ToArray();
                foreach (var path in complete)
                    completed[(string)typeof(ResourcePool).GetMethod("ContainerKey", Hidden).Invoke(null, [Full(path)])] = (ResourceType.All, AccessLevel.AccessFull);
                foreach (var name in arrived)
                    Arrive(name, "chr/c0000.chrbnd");
            }
            var given = pool.Handles.Where(h => h.IsLoaded() && Order(h) == long.MaxValue).ToHashSet();
            // A pair counts as tried until its texture has come, which the search looks at first
            var before = Tried().Where(p => !pool.IsLoaded<TextureResource>(p[(p.LastIndexOf('|') + 1)..])).ToHashSet();
            sequences.Clear();
            object[] arguments = [pool, 0];
            var load = (Task)Internal("ResourceFallbacks").GetMethod("LoadMissingTextures").Invoke(null, arguments);
            load.Wait();
            SpinWait.SpinUntil(() => ResourceManager.ActiveJobProgress.Keys.All(j => j.Finished));
            ResourceManager.ActiveJobProgress.Clear();
            Field<Dictionary<string, Task>>(pool, "_inFlight").Clear();
            searches.Add(new(complete, arrived, new(
                pool.Handles.Where(h => h.IsLoaded() && Order(h) == long.MaxValue && !given.Contains(h)).Select(h => h.Name).Order(StringComparer.Ordinal).ToArray(),
                Tried().Except(before).Select(p => p.TrimStart('/').ToLowerInvariant()).Order(StringComparer.Ordinal).ToArray(),
                sequences.OrderBy(s => s.Value).Select(s => Short(s.Key)).ToArray(), (int)arguments[1])));
        }
        project.VFS.Dispose();
        return new { Game = (int)game, GameFiles = gameFiles, ProjectFiles = projectFiles, Rules = new[] { rules.Maps, rules.Objects, rules.Characters }, Names = names, Loaded = loaded, Searches = searches };
    }
}
