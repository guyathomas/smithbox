using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Renderer;

namespace Smithbox.Parity.RendererLocatorsFixtures;

/// <summary>
/// The virtual paths of models and textures, and the files they are in, for every game and many names. Then what depends on files,
/// with made-up projects, and the lookups in the shipped texture tables.
/// </summary>
/// <remarks>
/// Names with a backslash are left out: Path.Combine and Path.GetFileName take it for a separator on Windows only, where the
/// released program runs. The Rust tests have that rule on their own.
/// </remarks>
public sealed class RendererLocators : IFixtureGenerator
{
    public string Crate => "sb-project";

    private static readonly JsonSerializerOptions Compact = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private static readonly ProjectType[] Games = Enum.GetValues<ProjectType>().Where(g => g is not ProjectType.Undefined).ToArray();

    private Fixtures _fixtures;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        _fixtures = fixtures;

        // The application reads its assets beside the program
        var project = typeof(RendererLocators).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data"));
        var assets = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(assets))
            Directory.CreateSymbolicLink(assets, Path.Join(data, "Assets"));
        Environment.CurrentDirectory = data;
        Startup.Current ??= new Startup();
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        VirtualPaths();
        Models();
        Textures();
        Names();
        Case();
        Indexes(Path.Join(assets, "Texture Indexes"));
        Upgrades(Path.Join(assets, "Texture Upgrades"));

        var temp = Directory.CreateTempSubdirectory("RendererLocators").FullName;
        try
        {
            Files(temp);
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    /// <summary>One line for each entry, so that a change can be read</summary>
    private void Lines(string name, IEnumerable<(string Key, object Value)> entries)
    {
        var lines = entries.Select(e => $"{JsonSerializer.Serialize(e.Key, Compact)}: {JsonSerializer.Serialize(e.Value, Compact)}");
        _fixtures.Bytes($"locators/{name}.json", Encoding.UTF8.GetBytes("{\n" + string.Join(",\n", lines) + "\n}\n"));
    }

    /// <summary>A project without files</summary>
    private static ProjectEntry Empty(ProjectType game)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        project.VFS = new ProjectVFS(project);
        return project;
    }

    private static string Run(Func<string> call)
    {
        try
        {
            return call();
        }
        catch (Exception e) when (e is ArgumentException or IndexOutOfRangeException)
        {
            return $"<{e.GetType().Name}>";
        }
    }

    /// <summary>What each game gives, with the games that give the same together</summary>
    private static Dictionary<string, string> PerGame(Func<ProjectEntry, string> call) => Games
        .GroupBy(g => Run(() => call(Empty(g))))
        .ToDictionary(g => g.Key, g => string.Join(' ', g));

    ///------------------------------------------------------------
    /// PathBuilder
    ///------------------------------------------------------------
    private static readonly string[] MapIds =
        ["m10_00_00_00", "m60_42_36_00", "M10_00_00_00", "m100", "m1000_00", "m100_x y", "m10_00_00", "m10_00_00_0a", "xm10_00_00_00", "m29_12_34_56", "m99_00_00_01", "m", "", "é", "日本語"];

    private static readonly string[] Ids =
    [
        "c1000", "C1000", "c0", "o0100", "aeg099_001", "AEG099_001", "aeg09", "aet001_000", "aet00", "hd_m_1000", "lg_m_1000", "leg_m_1000", "am_m_1000", "as_m_1000", "bd_m_1000", "fa_m_1000",
        "fc_m_1000", "fg_a_0100", "sd_a_0100", "wp_a_0100", "wp_a_0100_l", "wp", "wp_", "_l", "common_body", "ic_area_01", "ic_list_01", "ic_cm_01", "ei_01", "ic_ca_01", "map_name_01", "vi_01",
        "my_vi_ei_ic_ca", "01_common", "systex", "frpg_sfxbnd_c1000", "", "m", "x", "é", "ÉÉÉÉÉÉÉ", "İı", "日本語の名前テスト", "𝒳𝒴", "𝒳𝒴𝒵123", "a𝒳𝒴𝒵𝒳", "a b", " a ", "a.", ".", "..", "a.b.c", "con", "a:b", "a*b", "a\tb"
    ];

    private void VirtualPaths()
    {
        var paths = new List<string>
        {
            "", "/", "//", "loose", "loose/", "loose/flver", "loose/flver/", "loose/flver/C1000.flver", "loose/flver/a b/c", "loose/hkx/a", "unknown", "unknown/thing", "map", "map/", "map/tex", "map/tex/m10",
            "map/m10_00_00_00", "map/m10_00_00_00/", "map/m10_00_00_00/thing", "chr", "chr/", "chr/c1000", "chr/c1000/", "chr/c1000/thing", "obj", "obj/o0100", "obj/o0100/thing", "parts", "parts/x", "parts/x/thing",
            "menu", "menu/x", "menu/x/thing", "aet", "aet/x", "aat", "aat/x", "systex", "systex/x", "sfx", "sfx/x", "other", "other/x", "CHR/c1000/model", "chr/c1000/Model", "/chr/c1000/model", "chr//model", "chr/c1000//model"
        };
        foreach (var map in MapIds)
        {
            paths.AddRange(new[]
            {
                $"map/tex/{map}/0000", $"map/tex/{map}/own", $"map/tex/{map}/gienv", $"map/tex/{map}/tex", $"map/tex/{map}/", $"map/{map}/model", $"map/{map}/model/m0000B0", $"map/{map}/model/m0000b0/m0000b0.flver",
                $"map/{map}/hit/lo", $"map/{map}/hit/lo/h0000b0.hkx", $"map/{map}/hit/hi/h0000b0.hkx", $"map/{map}/hit/fa/h0000b0.hkx", $"map/{map}/hit/xx/h0000b0.hkx", $"map/{map}/hit",
                $"map/{map}/connect/lo", $"map/{map}/connect/hi/h0000b0.hkx", $"map/{map}/connect/fa/h0000b0.hkx", $"map/{map}/connect", $"map/{map}/nav", $"map/{map}/nav/n0000.nvm",
                $"map/{map}/navvol", $"map/{map}/envmap", $"map/{map}/envmap/{map}_envmap_00"
            });
        }
        foreach (var id in Ids)
        {
            paths.AddRange(new[]
            {
                $"map/m10_00_00_00/model/{id}", $"map/m10_00_00_00/envmap/{id}", $"chr/{id}/model", $"chr/{id}/tex/low", $"obj/{id}/model", $"obj/{id}/collision/{id}.hkx", $"parts/{id}/model",
                $"parts/{id}/tex/tpf", $"parts/{id}/tex/other", $"menu/{id}/tex", $"aet/{id}/tex"
            });
        }
        paths.AddRange(new[] { "chr/c1000/model/c1000.flver", "chr/c1000/tex/high", "chr/c1000/tex/low/more", "parts/common_body/tex/low", "obj/aeg099_001/collision", "obj/o0100/collision/o0100.hkx/more", "menu/ic_area_01/tex/more", "aat/a/tex", "systex/a/tex", "sfx/a/tex", "other/a/tex" });

        Lines("paths", paths.Distinct().Select(p => (p, (object)PerGame(project => PathBuilder.GetRelativePath(project, p)))));
        // Those with a rule of their own have neighbours without one
        Lines("asset_maps", MapIds.Concat(["m28_00_00_01", "m98_00_00_01", "M29_00_00_01"]).Select(m => (m, (object)PerGame(project => PathBuilder.GetAssetMapID(project, m)))));
        RandomPaths();
    }

    /// <summary>Digests of what many paths of random parts give, for each game and first part. A test in Rust makes the same paths</summary>
    /// <remarks>None of the parts is one that can't be the name of a file, and none has "lg", which the Rust does differently</remarks>
    private void RandomPaths()
    {
        string[] kinds = ["loose", "map", "chr", "obj", "parts", "menu", "aet", "aat", "systex", "sfx", "other"];
        string[] names = ["flver", "tex", "m10_00_00_00", "m60_42_36_00", "m99_00_00_01", "M10_00_00_00", "m100", "m10_00", "c1000", "AEG099_001", "aeg0", "wp_a_0100_l", "WP_A_0100", "hd_m_1000", "am_1", "common_body", "ic_area_1", "vi_ei_1", "é日本語", "𝒳𝒴𝒵", "m", ""];
        string[] words = ["model", "tex", "hit", "connect", "nav", "navvol", "envmap", "collision", "m10_00_00_00", "0000", "Tex", ""];
        string[] details = ["lo", "hi", "fa", "low", "tpf", "own", "gienv", "tex", "h0000B0.hkx", "a.b.hkx", "é", ""];
        ulong state = 1;
        string Pick(string[] parts)
        {
            state = unchecked(state * 6364136223846793005 + 1442695040888963407);
            return parts[(state >> 33) % (ulong)parts.Length];
        }
        var projects = Games.Select(Empty).ToArray();
        _fixtures.Json("locators/random_paths.json", new
        {
            Kinds = kinds, Names = names, Words = words, Details = details,
            Digests = kinds.ToDictionary(k => k, kind =>
            {
                string[][] parts = [names, words, details, details];
                var paths = Enumerable.Range(0, 3000).Select(i => string.Join('/', parts[..(i % 5)].Select(Pick).Prepend(kind))).ToArray();
                return projects.ToDictionary(p => p.Descriptor.ProjectType.ToString(), project => Digest(paths.Select(path =>
                {
                    var result = Run(() => PathBuilder.GetRelativePath(project, path));
                    return result.StartsWith('<') ? "/" : result.StartsWith('/') ? result : "/" + result;
                })));
            })
        });
    }

    ///------------------------------------------------------------
    /// ModelLocator and TextureLocator
    ///------------------------------------------------------------
    /// <summary>Its fields, then what it is called and where it is. "-" stands for null, "none" for an asset without a place</summary>
    private static string Describe(ProjectEntry project, ResourceDescriptor asset)
    {
        if (!asset.IsValid() || asset.AssetPath == "null")
            return "none";
        return string.Join("|", asset.AssetName ?? "-", asset.AssetArchiveVirtualPath ?? "-", asset.AssetVirtualPath ?? "-", asset.Name, asset.GetContainerPath(project) ?? "-");
    }

    private static readonly (string Map, string Model)[] MapModels =
    [
        ("m10_00_00_00", "m2201B1"), ("m10_00_00_00", "m2201B1A10"), ("m10_00_00_00", "m2201b1a10"), ("m10_00_00_00", "m2201B1A11"), ("m60_42_36_00", "h000100"), ("m10_00_00_00", "h0029B1A10"),
        ("M10_00_00_00", "H0000"), ("m10_00_00_00", "é0"), ("m10_00_00_00", "𝒳0"), ("m10_00_00_00", "m"), ("m10_00_00_00", ""), ("mｍ0", "m0aＭ0"), ("mｍ0", "m0aｍ0"), ("m10", "m0"), ("m1", "m0"), ("m", "m0"), ("", "m0"), ("", "")
    ];

    private static readonly string[] ModelIds = ["c1000", "C1000", "o0100", "aeg099_001", "AEG099_001", "aeg0", "wp_a_0100", "hd_m_1000", "WP_A_0100_L", "m", "", "éß", "日本語の名前", "a b", "aegi_ıſÿ"];

    private static readonly HavokCollisionType[] Layers = Enum.GetValues<HavokCollisionType>().Append((HavokCollisionType)7).ToArray();

    private void Models()
    {
        var calls = new List<(string, Func<ProjectEntry, string>)>();
        void Add(string name, Func<ProjectEntry, ResourceDescriptor> call) => calls.Add((name, project => Describe(project, call(project))));

        foreach (var (map, model) in MapModels)
        {
            calls.Add(($"asset_name|{map}|{model}", p => ModelLocator.MapModelNameToAssetName(p, map, model)));
            calls.Add(($"model_name|{map}|{model}", p => ModelLocator.GetMapModelName(p, map, model)));
            Add($"map_piece|{map}|{model}", p => ModelLocator.GetMapModel(p, map, model, model));
            foreach (var layer in Layers)
                Add($"map_collision|{map}|{model}|{(int)layer}", p => ModelLocator.GetMapCollisionModel(p, map, model, false, layer));
            Add($"connect_collision|{map}|{model}", p => ModelLocator.GetMapCollisionModel(p, map, model, true, HavokCollisionType.High));
            Add($"nvm|{map}|{model}", p => ModelLocator.GetMapNVMModel(p, map, model));
            Add($"navmesh|{map}|{model}", p => ModelLocator.GetHavokNavmeshModel(p, map, model));
        }
        foreach (var map in MapModels.Select(m => m.Map).Distinct())
        {
            Add($"navmeshes|{map}", p => ModelLocator.GetHavokNavmeshes(p, map));
            Add($"nav_volumes|{map}", p => ModelLocator.GetHavokNavVolumes(p, map));
            Add($"nav_volume|{map}", p => ModelLocator.GetHavokNavVolumeModel(p, map));
        }
        foreach (var id in ModelIds)
        {
            Add($"character|{id}", p => ModelLocator.GetChrModel(p, id, id));
            Add($"object|{id}", p => ModelLocator.GetObjModel(p, id, id));
            Add($"part|{id}", p => ModelLocator.GetPartsModel(p, id, id));
            Add($"object_collision|{id}|{id}_1", p => ModelLocator.GetObjCollision(p, id, $"{id}_1"));
            Add($"object_collision|{id}|{id}_1|{id}_l.hkx", p => ModelLocator.GetObjCollision(p, id, $"{id}_1", $"{id}_l.hkx"));
            Add($"placed_object_collision|{id}|0", p => ModelLocator.GetMapObjCollision(p, id, HavokCollisionType.Low));
        }
        Lines("models", calls.Select(c => (c.Item1, (object)PerGame(c.Item2))));
    }

    private void Textures()
    {
        var calls = new List<(string, Func<ProjectEntry, string>)>();
        void Add(string name, Func<ProjectEntry, ResourceDescriptor> call) => calls.Add((name, project => Describe(project, call(project))));

        foreach (var map in new[] { "m10_00_00_00", "m10", "M10_00_00_00", "m1", "", "日本語", "a𝒳𝒴" })
        {
            // Demon's Souls needs a file list, so it is in the made-up projects
            calls.Add(($"map_textures|{map}", p => p.Descriptor.ProjectType is ProjectType.DES
                ? "files"
                : string.Join("; ", TextureLocator.GetMapTextureVirtualPaths(p, map).Select(t => Describe(p, t)))));
            Add($"dol_lightmaps|{map}", _ => TextureLocator.GetDolLightmapVirtualPath(map));
            Add($"env_map_textures|{map}", _ => TextureLocator.GetEnvMapTextureVirtualPath(map, $"{map}_envmap_00_High_00"));
        }
        foreach (var id in ModelIds.Concat(["AEG099_aeg", "aeg_AEG", "aet001_000", "AET001_000_L"]))
        {
            Add($"character_textures|{id}", p => TextureLocator.GetCharacterTextureVirtualPath(p, id));
            // The other one that callers load leads to the same file
            calls.Add(($"character_textures_binder|{id}", p => TextureLocator.GetCharacterTextureVirtualPath(p, id, true).GetContainerPath(p)));
            Add($"object_textures|{id}", p => TextureLocator.GetObjectTextureVirtualPath(p, id));
            Add($"part_textures|{id}", p => TextureLocator.GetPartTextureVirtualPath(p, id));
            Add($"asset_textures|{id}", p => TextureLocator.GetAssetTextureVirtualPath(p, id));
            Add($"common_textures|{id}", p => TextureLocator.GetCharacterCommonTextureVirtualPath(p, id));
        }
        calls.Add(("des_common_textures", p => string.Join("; ", TextureLocator.GetDesCommonTextureVirtualPaths(p).Select(t => Describe(p, t)))));
        Add("system_textures", p => TextureLocator.GetSystexTextureVirtualPath(p, "systex"));
        Lines("textures", calls.Select(c => (c.Item1, (object)PerGame(c.Item2))));
    }

    ///------------------------------------------------------------
    /// Names
    ///------------------------------------------------------------
    private void Names()
    {
        string[] names =
        [
            "", "a", "A.DCX", @"N:\GR\data\Model\chr\c1234.flver.dcx", "c1234.flver", "C1234", "a/b\\c.tga", "a\\b/c.TGA", "a/", "a\\", ".dds", ".dcx.dds", "a.dds.dds", "a.tif", "a.tiff", "a.jpeg", "a.b", "a.b.png.bmp.jpg",
            "a.tpf", "a.tpf.dcx", ".tpf", "tpf", "x.TPF.DCX", "a.tpfbhd", "a.hkx.", "a.nvm.flv", "É.DDS", "Ｗ.dds", "İ.dds", "ΑΣ.dds", "𐐀.tga", "a.ddſ", "a.dcx ", "WP_A_0100_n.tif.dds"
        ];
        string[][] nested =
        [
            ["chr/c1202.chrbnd.dcx", "c1202.chrtpfbhd"], ["/chr/c1202.chrbnd", @"N:\x\C1202.CHRTPFBHD.DCX"], [@"C:\Game\chr\c1202.chrbnd", "c1202.chrtpfbhd"], ["c1202.chrbnd", "a.tpfbhd"], ["a/b", "bhdbhd"], ["a/b", "é_bhd_x"],
            ["a/b", "none"], ["a/b", ".dcx"], ["a/b", ""], ["", "a.bhd"], ["a/", "a.bhd"], ["a\\b/c\\d", "x/a.bhd"]
        ];
        _fixtures.Json("locators/names.json", new
        {
            Names = names.Select(n => new { Name = n, Normalized = ResourceName.Normalize(n), File = ResourceName.FileName(n), IsTpf = LocatorUtils.IsTPF(n) }),
            Nested = nested.Select(n => new { Binder = n[0], Header = n[1], Data = ResourceName.NestedSplitDataPath(n[0], n[1]) })
        });
    }

    /// <summary>The characters that OrdinalIgnoreCase takes for each other, below U+20000</summary>
    private void Case()
    {
        var groups = new Dictionary<string, StringBuilder>(StringComparer.OrdinalIgnoreCase);
        for (var c = 0; c < 0x20000; c++)
        {
            if (c is >= 0xD800 and < 0xE000)
                continue;
            var text = char.ConvertFromUtf32(c);
            if (!groups.TryGetValue(text, out var group))
                groups[text] = group = new StringBuilder();
            group.Append(text);
        }
        _fixtures.Bytes("locators/same_letters.txt", Encoding.UTF8.GetBytes(string.Concat(groups.Values.Select(g => g.ToString()).Where(g => new StringInfo(g).LengthInTextElements > 1 || g.EnumerateRunes().Count() > 1).Select(g => g + "\n"))));
    }

    ///------------------------------------------------------------
    /// The shipped tables
    ///------------------------------------------------------------
    /// <summary>FNV-1a over the lines, and how many there are</summary>
    private static string Digest(IEnumerable<string> lines)
    {
        ulong hash = 0xcbf29ce484222325;
        var count = 0;
        foreach (var line in lines)
        {
            count++;
            foreach (var b in Encoding.UTF8.GetBytes(line + "\n"))
                hash = unchecked((hash ^ b) * 0x100000001b3);
        }
        return $"{count} {hash:x16}";
    }

    private static List<string> NamesIn(string file, string table)
    {
        if (!File.Exists(file))
            return [];
        using var json = JsonDocument.Parse(File.ReadAllText(file));
        return json.RootElement.GetProperty(table).EnumerateObject().Select(e => e.Name).ToList();
    }

    private void Indexes(string folder)
    {
        var games = new List<(string, object)>();
        foreach (var game in Enum.GetValues<ProjectType>())
        {
            var index = TextureNameIndex.Get(game);
            var names = NamesIn(Path.Join(folder, $"{game}.json"), "Textures");
            string Line(string name) => $"{name}: {string.Join(' ', index.Find(name).Select(c => $"{c.Path},{c.Rank}"))}";
            var odd = names.Where(n => !Ascii.IsValid(n)).Select(n => n.ToUpperInvariant()).Take(3).Concat(["nothing", "", "ß"]);
            games.Add((game.ToString(), index == null ? null : new { Textures = Digest(names.Select(Line)), Upper = Digest(names.Select(n => Line(string.Concat(n.Select(c => char.IsAsciiLetterLower(c) ? (char)(c - 32) : c))))), Odd = odd.Select(Line) }));
        }
        Lines("indexes", games);
    }

    private void Upgrades(string folder)
    {
        var names = NamesIn(Path.Join(folder, "BB.json"), "Upgrades");
        var project = Empty(ProjectType.BB);
        Lines("upgrades", names.Concat(names.Take(3).Select(n => n.ToUpperInvariant())).Concat(["nothing", ""]).Select(n => (n, (object)TextureUpgrades.Resolve(project, n))));
    }

    ///------------------------------------------------------------
    /// With files
    ///------------------------------------------------------------
    private sealed record Made(string[] Project, string[] Game, Dictionary<string, string[]> Results);

    private static void Put(string root, IEnumerable<string> files)
    {
        Directory.CreateDirectory(root);
        foreach (var file in files)
        {
            var path = Path.Join(root, file);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllText(path, "");
        }
    }

    private static int _made;

    private static ProjectEntry Open(string temp, ProjectType game, string[] projectFiles, string[] gameFiles)
    {
        var root = Path.Join(temp, $"{_made++}");
        Put(Path.Join(root, "project"), projectFiles);
        Put(Path.Join(root, "game"), gameFiles);
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game, ProjectPath = Path.Join(root, "project"), DataPath = Path.Join(root, "game") } };
        project.VFS = new ProjectVFS(project);
        project.VFS.Initialize();
        project.Locator = new ProjectFileLocator(project);
        project.Locator.Initialize(null, true).Wait();
        return project;
    }

    private static string[] List(Func<IEnumerable<string>> call)
    {
        try
        {
            return call().ToArray();
        }
        catch (ArgumentException e)
        {
            return [$"<{e.GetType().Name}>"];
        }
    }

    private void Files(string temp)
    {
        var made = new List<(string, object)>();
        void Make(ProjectType game, string[] projectFiles, string[] gameFiles, params (string, Func<ProjectEntry, IEnumerable<string>>)[] calls)
        {
            var project = Open(temp, game, projectFiles, gameFiles);
            made.Add((game.ToString(), new Made(projectFiles, gameFiles, calls.ToDictionary(c => c.Item1, c => List(() => c.Item2(project))))));
            project.VFS.Dispose();
        }
        (string, Func<ProjectEntry, IEnumerable<string>>) File(string path) => ($"file|{path}", p => [PathBuilder.GetRelativePath(p, path)]);
        (string, Func<ProjectEntry, IEnumerable<string>>) MapTextures(string map) =>
            ($"map_textures|{map}", p => TextureLocator.GetMapTextureVirtualPaths(p, map).Select(t => $"{t.AssetVirtualPath} {t.GetContainerPath(p)}"));
        (string, Func<ProjectEntry, IEnumerable<string>>) References(string path) =>
            ($"references|{path}", p => TextureLocator.GetDesReferencedTextureContainers(p, path).Select(t => t.GetContainerPath(p)));

        string[] texturePaths =
        [
            @"N:\DemonsSoul\data\Model\chr\c1000\tex\c1000_body.tga", @"N:\DemonsSoul\data\Model\CHR\C2000\TEX\x.tga", @"N:\data\Model\chr\c3000\tex\x.tga", @"N:\data\Model\obj\o0000\tex\x.tga", @"N:\data\Model\obj\o0001\tex\x.tga",
            @"N:\data\Model\map\m02\tex\x.tga", @"N:\data\Model\map\m02_00_00_00\tex\x.tga", @"N:\data\Model\map\m03\tex\x.tga", @"N:\data\Model\map\m0\tex\x.tga", @"N:\data\Model\map\tex\x.tga", @"N:\data\Model\map\m07\tex\x.tga",
            @"N:\data\Model\parts\Weapon\WP_A_1509\tex\x.tga", @"N:\data\Model\parts\WP_A_1509\tex\x.tga", @"N:\data\Model\parts\Weapon\WP_A_9999\tex\x.tga", @"N:\data\Model\parts\tex\x.tga", @"N:\data\Model\chr\tex\x.tga",
            @"N:\data\Model\obj\c1000\tex\x.tga", @"N:\data\Model\map\c1000\tex\x.tga", @"N:\data\Model\parts\c1000\tex\x.tga", @"N:\data\Model\chr\o0000\tex\x.tga", @"N:\data\Model\parts\parts\tex\x.tga",
            "chr/c1000/tex", "chr/c1000/tex/", "chr/c1000", "tex/x.tga", "tex", "c1000_body", "", "  ", @"\\\\", @"map\m02\chr\c1000\tex\x.tga", @"chr\c1000\tex\map\m02\x.tga", @"chr\c1000\tex\map\m02\tex\x.tga", "other/tex/a", "chr/é/tex/a"
        ];
        Make(ProjectType.DES,
        [
            "map/m02_00_00_00/m0000b0.flver.dcx", "map/m02_00_00_00/m0001b0.flver", "chr/c1000/c1000.chrbnd.dcx", "chr/c1000/c1000.chrbnd", "chr/c4000/c4000.chrbnd", "map/m02/m02_0000.tpf.dcx", "map/m02/m02_0000.tpf", "map/m02/m02_7777.tpf",
            "map/m02/m02_9999.tpf.dcx", "map/m02/m02_9998_long.tpf.dcx", "map/m02/m02_5555.objbnd.dcx", "map/m02/below/m02_0001.tpf.dcx", "map/m02_00_00_00/m02_00_00_00.tpf", "map/m05/m05_0000.tpf.dcx", "map/m05/x.tpf", "parts/common_body.tpf", "obj/o0000.objbnd.dcx"
        ],
        [
            "map/m02_00_00_00/m0001b0.flver.dcx", "map/m02_00_00_00/m0002b0.flver", "chr/c1000/c1000.tpf", "chr/c2000/c2000.chrbnd.dcx", "chr/c2000/c2000.tpf", "map/m02/m02_0001.tpf.dcx", "map/m02/m02_0001.tpf", "map/m02/m02_0002.tpf",
            "map/m03/m03_0000.tpf.dcx", "map/m03_01_00_00/m03_01_00_00.tpf", "parts/wp_a_1509.partsbnd.dcx"
        ],
        new[] { "m0000b0", "m0001b0", "m0002b0", "m0003b0" }.Select(m => File($"map/m02_00_00_00/model/{m}"))
            .Concat(new[] { "c1000", "c2000", "c3000", "c4000" }.SelectMany(c => new[] { File($"chr/{c}/model"), File($"chr/{c}/tex") }))
            .Concat(new[] { "m02_00_00_00", "m02", "m02_01_00_00", "m03_01_00_00", "m05_00_00_00", "m07", "xyz_", "m0" }.Select(MapTextures))
            .Concat(texturePaths.Select(References)).ToArray());

        Make(ProjectType.DS1, ["chr/c1000/c1000.tpf", "chr/c4000/c4000_01.tpf"], ["chr/c2000/c2000.tpf", "chr/c2000.chrbnd", "chr/c3000.chrbnd"],
            new[] { "c1000", "c2000", "c3000", "c4000" }.SelectMany(c => new[] { File($"chr/{c}/tex"), File($"chr/{c}/tex/low"), File($"chr/{c}/model") }).ToArray());

        // Which layers of the collision are there: high in the project, low in the game, both, the other way round, none
        foreach (var game in new[] { ProjectType.ER, ProjectType.NR, ProjectType.AC6, ProjectType.DB_NT, ProjectType.DB })
        {
            string Collision(string asset, string layer) => PathBuilder.GetRelativePath(Empty(game), $"obj/{asset}/collision/{asset}_{layer}.hkx").TrimStart('/');
            string[] assets = ["aeg001_001", "aeg001_002", "aeg001_003", "aeg001_004", "AEG001_005", "aeg0"];
            Make(game, [Collision(assets[0], "h"), Collision(assets[2], "l"), Collision(assets[4], "h")], [Collision(assets[1], "l"), Collision(assets[2], "h")],
                assets.SelectMany(a => Layers.Select(l => ((string, Func<ProjectEntry, IEnumerable<string>>))($"placed_object_collision|{a}|{(int)l}", p => [Describe(p, ModelLocator.GetMapObjCollision(p, a, l))]))).ToArray());
        }

        Make(ProjectType.BB, ["chr/c1020.chrbnd.dcx"], ["chr/c1020.chrbnd.dcx", "chr/c1050.chrbnd.dcx"],
            NamesIn(Path.Join(AppContext.BaseDirectory, "Assets", "Texture Upgrades", "BB.json"), "Upgrades").Select(n => ((string, Func<ProjectEntry, IEnumerable<string>>))($"upgraded|{n}", p => [TextureUpgrades.Resolve(p, n)])).ToArray());
        Lines("files", made);

        Choices(temp);
    }

    private sealed record Choice(string Name, string[] Loaded, string[] Queued, string[] Tried, string Chosen);

    /// <summary>The container for a missing texture, with some of its containers there, loaded, on their way or tried in vain</summary>
    private void Choices(string temp)
    {
        var completed = typeof(ResourcePool).GetField("_completed", BindingFlags.NonPublic | BindingFlags.Instance);
        var gate = typeof(ResourcePool).GetField("_lock", BindingFlags.NonPublic | BindingFlags.Instance);
        var made = new List<(string, object)>();
        foreach (var game in new[] { ProjectType.DES, ProjectType.DS2S, ProjectType.AC6 })
        {
            var random = new Random(1);
            var index = TextureNameIndex.Get(game);
            var names = index.Textures.Where(t => t.Value.Length is > 2 and < 8).Select(t => t.Key).Order(StringComparer.Ordinal).ToArray();
            random.Shuffle(names);
            names = names[..60];
            var containers = names.SelectMany(n => index.Find(n)).Select(c => c.Path).Distinct().Order(StringComparer.Ordinal).ToArray();
            var there = containers.Where(_ => random.Next(3) > 0).ToArray();
            string[] projectFiles = there.Where((_, i) => i % 2 == 0).ToArray(), gameFiles = there.Where((_, i) => i % 2 == 1).ToArray();
            var project = Open(temp, game, projectFiles, gameFiles);

            var choices = names.Select(name =>
            {
                var holders = index.Find(name).Select(c => c.Path).ToArray();
                string[] Some(int of) => holders.Where(_ => random.Next(of) == 0).ToArray();
                string[] loaded = Some(12), queued = Some(12), tried = Some(3);
                var pool = (ResourcePool)RuntimeHelpers.GetUninitializedObject(typeof(ResourcePool));
                gate.SetValue(pool, new object());
                completed.SetValue(pool, loaded.ToDictionary(p => p.TrimStart('/'), _ => (ResourceType.Texture, AccessLevel.AccessFull)));
                var chosen = TextureNameIndex.ChooseContainer(project, pool, name.ToUpperInvariant(), tried.ToHashSet(StringComparer.OrdinalIgnoreCase), queued.ToHashSet(StringComparer.OrdinalIgnoreCase));
                return new Choice(name.ToUpperInvariant(), loaded, queued, tried, chosen);
            }).ToArray();
            project.VFS.Dispose();
            made.Add((game.ToString(), new { Project = projectFiles, Game = gameFiles, Choices = choices }));
        }
        Lines("choices", made);
    }
}
