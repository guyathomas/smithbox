using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using System.Reflection;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamBankFixtures;

/// <summary>
/// Small projects of every game: their files, what C# loads from them, a few edits, and the files C# saves then. A case is
/// one file, with the contents in Base64.
/// </summary>
public sealed class ParamBank : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string Dcx10000 = nameof(DCXType.DCX_DFLT_10000_44_9);

    /// <summary>A binder or a loose param. Entries are "name:paramdef file", with "!type" for another type in the file.</summary>
    private sealed record Source(string Path, string Kind, string Compression, string Version, string[] Entries);

    private sealed record Case(string Name, ProjectType Game, Source[] InGame, Source[] InProject, string[] Edited)
    {
        public Dictionary<string, object> Settings = [];
        /// <summary>C# loses what is unsaved here, so only the inputs are used.</summary>
        public bool IsWrong;
    }

    private static Source Bnd3(string path, string compression, params string[] entries) => new(path, "bnd3", compression, "07D7R6", entries);
    private static Source Bnd4(string path, string compression, params string[] entries) => new(path, "bnd4", compression, "13010000", entries);
    private static Source Regulation(string path, string kind, string version, params string[] entries) => new(path, kind, null, version, entries);
    private static Source Loose(string path, string compression, string entry) => new(path, "loose", compression, "", [entry]);

    private static IEnumerable<Case> Cases()
    {
        string[] des = ["GameAreaParam:GameAreaParam", "SkeletonParam:SkeletonParam", "Unknown:GameAreaParam!NOT_A_TYPE"];
        const string desFolder = "param/gameparam/";
        yield return new("des", ProjectType.DES, [Bnd3($"{desFolder}gameparamna.parambnd.dcx", "DCX_EDGE", des),
            Bnd3("param/drawparam/a01_drawparam.parambnd.dcx", "DCX_EDGE", "m01_Colors:MenuParamColorTable")], [], ["GameAreaParam", "m01_Colors"]);
        yield return new("des_plain", ProjectType.DES, [Bnd3($"{desFolder}gameparam.parambnd", "None", des)], [], ["SkeletonParam"]);

        string[] ds1 = ["LodBank:LodBank", "MenuColorTableParam:MenuParamColorTable", "m99_ToneMapBank:LodBank"];
        yield return new("ds1", ProjectType.DS1, [Bnd3("param/GameParam/GameParam.parambnd", "None", ds1)], [], ["LodBank"]);
        yield return new("ds1_dcx", ProjectType.DS1, [Bnd3("param/GameParam/GameParam.parambnd.dcx", "DCX_DFLT_10000_24_9", ds1)], [], ["LodBank"]);
        yield return new("ds1r", ProjectType.DS1R, [Bnd3("param/GameParam/GameParam.parambnd.dcx", "DCX_DFLT_10000_24_9", ds1),
            Bnd3("param/drawparam/a10_drawparam.parambnd.dcx", "DCX_DFLT_10000_24_9", "m10_LodBank:LodBank"),
            Bnd3("param/drawparam/a11_drawparam.parambnd.dcx", "DCX_DFLT_10000_24_9", "m11_LodBank:LodBank")], [], ["MenuColorTableParam", "m10_LodBank"]);

        string[] ds2 = ["EnemyParam:CHUNK_PHASE_PARAM", "MapStateActParam:MAP_STATEACT_PARAM"];
        const string regulation2 = "enc_regulation.bnd.dcx";
        var generator = Loose("Param/generatorparam_m10_02_00_00.param", "None", "generatorparam_m10_02_00_00:GENERATOR_REGIST_PARAM");
        foreach (var game in new[] { ProjectType.DS2, ProjectType.DS2S })
        {
            var name = game.ToString().ToLowerInvariant();
            yield return new($"{name}_encrypted", game, [Regulation(regulation2, "reg", "14.04.21", ds2), generator], [], ["MapStateActParam", "generatorparam_m10_02_00_00"]);
            yield return new($"{name}_plain", game, [Regulation(regulation2, "reg", "14.04.21", ds2), generator], [Regulation(regulation2, "bnd4", "14.04.21", ds2)], ["EnemyParam"])
                { Settings = { ["ParamEditor_Row_Name_Strip_DS2"] = false } };
        }
        var looseEnemies = Loose("Param/EnemyParam.param", "None", "EnemyParam:CHUNK_PHASE_PARAM");
        yield return new("ds2s_loose", ProjectType.DS2S, [Regulation(regulation2, "reg", "14.04.21", ds2), generator], [Regulation(regulation2, "bnd4", "14.04.21"),
            looseEnemies, Loose("Param/MapStateActParam.param", "None", "MapStateActParam:MAP_STATEACT_PARAM")], ["EnemyParam"])
            { Settings = { ["ParamEditor_Loose_Param_Mode_DS2"] = true } };
        yield return new("ds2s_first_loose", ProjectType.DS2S, [Regulation(regulation2, "reg", "14.04.21", ds2)], [], ["EnemyParam"])
            { Settings = { ["ParamEditor_Loose_Param_Mode_DS2"] = true }, IsWrong = true };
        yield return new("ds2s_repack", ProjectType.DS2S, [Regulation(regulation2, "reg", "14.04.21", ds2)], [Regulation(regulation2, "bnd4", "14.04.21"),
            looseEnemies, Loose("Param/MapStateActParam.param", "None", "MapStateActParam:MAP_STATEACT_PARAM")], ["EnemyParam"])
            { Settings = { ["ParamEditor_Repack_Loose_Params_DS2"] = true } };

        string[] ds3 = ["BulletCreateLimitParam:BulletCreateLimitParam", "GameProgressParam:GameProgressParam", "EnemyCommonParam.stayparam:EnemyCommonParam", "Unknown:GameProgressParam!NOT_A_TYPE"];
        const string loose3 = "param/gameparam/gameparam_dlc2.parambnd.dcx";
        var draw3 = Bnd4("param/drawparam/default_drawparam.parambnd.dcx", Dcx10000, "default_LodBank:LodBank!LOD_BANK");
        yield return new("ds3", ProjectType.DS3, [Regulation("Data0.bdt", "reg", "07D7R6", ds3), draw3], [], ["GameProgressParam", "EnemyCommonParam", "default_LodBank"]);
        yield return new("ds3_first_loose", ProjectType.DS3, [Regulation("Data0.bdt", "reg", "07D7R6", ds3)], [], ["GameProgressParam"])
            { Settings = { ["ParamEditor_Loose_Param_Mode_DS3"] = true } };
        yield return new("ds3_loose", ProjectType.DS3, [Regulation("Data0.bdt", "reg", "07D7R6", ds3)],
            [Bnd4(loose3, Dcx10000, "BulletCreateLimitParam:BulletCreateLimitParam", "GameProgressParam:GameProgressParam")], ["GameProgressParam", "EnemyCommonParam"])
            { Settings = { ["ParamEditor_Loose_Param_Mode_DS3"] = true } };

        const string gameParam = "param/gameparam/gameparam.parambnd.dcx", system = "param/systemparam/systemparam.parambnd.dcx";
        const string graphics = "param/graphicsconfig/graphicsconfig.parambnd.dcx", events = "param/eventparam/eventparam.parambnd.dcx";
        yield return new("bb", ProjectType.BB, [Bnd4(gameParam, Dcx10000, "ResidentFxParam:ResidentFxParam", "ItemLotLvdepParam:ItemLotLvdepParam")], [], ["ItemLotLvdepParam"]);
        yield return new("sdt", ProjectType.SDT, [Bnd4(gameParam, Dcx10000, "BulletCreateLimitParam:BulletCreateLimitParam", "HitMaterialSpecialSettingParam:HitMaterialSpecialSettingParam!"),
            Bnd4(graphics, Dcx10000, "Gconfig_AAQuality:Gconfig_AAQuality"), Loose("map/m10_00_00_00/m10_00_00_00_farmodel.param.dcx", Dcx10000, "m10_00_00_00_farmodel:HitMaterialSpecialSettingParam")], [],
            ["HitMaterialSpecialSettingParam", "Gconfig_AAQuality", "m10_00_00_00_farmodel"]);

        string[] er = ["SeActivationRangeParam:SeActivationRangeParam", "ReverbAuxSendBusParam:ReverbAuxSendBusParam", "ChrModelParam:ChrModelParam",
            "PostureControlParam_WepRight:PostureControlParam_WepRight", "Unknown:ReverbAuxSendBusParam!NOT_A_TYPE"];
        var erSystem = Bnd4(system, Dcx10000, "ReverbAuxSendBusParam_System:ReverbAuxSendBusParam");
        // The row sizes of three versions, and a file that says it is newer than its rows
        foreach (var (name, version) in new[] { ("er_old", "10501000"), ("er", "11601000"), ("er_half", "11601000/10501000") })
            yield return new(name, ProjectType.ER, [Regulation("regulation.bin", "reg", version, er), erSystem], [], ["ChrModelParam", "SeActivationRangeParam"]);
        yield return new("er_project", ProjectType.ER, [Regulation("regulation.bin", "reg", "11601000", er), erSystem],
            [Regulation("regulation.bin", "reg", "11601000", er)], ["ReverbAuxSendBusParam", "ReverbAuxSendBusParam_System"]);
        yield return new("er_decrypted", ProjectType.ER, [Regulation("regulation.bin", "reg", "11601000", er), erSystem],
            [Regulation("regulation.bin", "bnd4", "11601000", er)], ["SeActivationRangeParam"]);
        yield return new("er_stripped", ProjectType.ER, [Regulation("regulation.bin", "reg", "11601000", er), erSystem], [], ["SeActivationRangeParam"])
            { Settings = { ["ParamEditor_Row_Name_Strip_ER"] = true, ["ParamEditor_Stripped_Row_Name_Load_ER"] = true } };
        yield return new("er_compression", ProjectType.ER, [Regulation("regulation.bin", "reg", "11601000", er), erSystem], [], ["SeActivationRangeParam", "ReverbAuxSendBusParam_System"])
            { Settings = { ["ParamEditor_CompressionOverride"] = ParamSaveCompressionType.DCX_DFLT_11000_44_9 } };
        yield return new("er_always", ProjectType.ER, [Regulation("regulation.bin", "reg", "11601000", er), erSystem], [], [])
            { Settings = { ["ParamEditor_Allow_Unmodified_Save"] = true } };

        yield return new("ac6", ProjectType.AC6, [Regulation("regulation.bin", "reg", "16000100", "WwiseValueToStrConvertParamFormat:WwiseValueToStrConvertParamFormat", "CutsceneReplaceSfxParam:CutsceneReplaceSfxParam!"),
            Bnd4(system, "DCX_DFLT_11000_44_9_15", "AccountParam:CutsceneReplaceSfxParam"), Bnd4(graphics, "DCX_DFLT_11000_44_9_15", "ActionButtonParam:CutsceneReplaceSfxParam"),
            Bnd4(events, "DCX_DFLT_11000_44_9_15", "ArenaParam:CutsceneReplaceSfxParam")], [], ["CutsceneReplaceSfxParam", "AccountParam", "ActionButtonParam", "ArenaParam"]);
        yield return new("nr", ProjectType.NR, [Regulation("regulation.bin", "reg", "10201000", "WorldMapPointIconParam:WorldMapPointIconParam", "SfxBlockResShareParam:SfxBlockResShareParam"),
            Bnd4(system, "DCX_ZSTD", "SubstoryLinkParam:SubstoryLinkParam"), Bnd4(events, "DCX_ZSTD", "DefeatBossSoulParam:DefeatBossSoulParam")], [], ["SfxBlockResShareParam", "DefeatBossSoulParam"]);
        foreach (var (game, path) in new[] { (ProjectType.DB_NT, "param/gameparam/gameparam_nt.parambnd.dcx"), (ProjectType.DB, gameParam) })
            // C# writes the file of the other one
            yield return new(game.ToString().ToLowerInvariant(), game, [Bnd4(path, "DCX_ZSTD", "KeyRepeat:KeyRepeat", "AnimWheelRotParam:AnimWheelRotParam"),
                Bnd4(system, "DCX_ZSTD", "SeActivationRangeParam:SeActivationRangeParam"), Bnd4(graphics, "DCX_ZSTD", "Gconfig_AAQuality:Gconfig_AAQuality")], [],
                ["KeyRepeat", "SeActivationRangeParam", "Gconfig_AAQuality"]) { IsWrong = game == ProjectType.DB };
    }

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(ParamBank).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The paramdefs are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));

        foreach (var one in Cases())
        {
            var temp = Directory.CreateTempSubdirectory("ParamBank").FullName;
            try
            {
                var settings = CFG.Current.ParamEditor;
                var defaults = Activator.CreateInstance(settings.GetType());
                foreach (var field in settings.GetType().GetFields(BindingFlags.Public | BindingFlags.Instance))
                    field.SetValue(settings, field.GetValue(defaults));
                foreach (var (name, value) in one.Settings)
                    settings.GetType().GetField(name).SetValue(settings, value);
                fixtures.Json($"param_bank/{one.Name}.json", Run(one, temp));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
    }

    private static object Run(Case one, string temp)
    {
        var defs = Path.Join("Assets", "PARAM", one.Game.ToString(), "Defs");
        foreach (var (folder, sources) in new[] { ("game", one.InGame), ("project", one.InProject) })
        {
            Directory.CreateDirectory(Path.Join(temp, folder));
            foreach (var source in sources)
                Put(Path.Join(temp, folder, source.Path), Build(one.Game, source, defs, folder == "project"));
        }
        var inputs = Read(temp);

        var entry = Open(one.Game, temp);
        var bank = entry.Handler.ParamData.PrimaryBank;
        var loaded = Dump(bank, entry.Handler.ParamData.VanillaBank);

        var edits = new List<object>();
        foreach (var name in one.Edited)
        {
            if (bank.Params.TryGetValue(name, out var param))
            {
                var bytes = param.Rows[2].GetRawData();
                bytes[0] ^= 1;
                param.Rows[2].SetRawData(bytes);
                param.Rows[0].Name = "renamed 名";
                ParamDirtyTracker.MarkDirty(param);
                edits.Add(new { Param = name, Data = Convert.ToHexString(bytes), Name = param.Rows[0].Name });
            }
            else
            {
                var stay = bank.StayParams[name];
                var cell = stay.Cells.First(c => c.Value is int or uint or float);
                cell.Value = Convert.ChangeType(7, cell.Value.GetType());
                ParamDirtyTracker.MarkDirty(stay);
                edits.Add(new { Param = name, Field = cell.Def.InternalName, Value = 7 });
            }
        }

        var isSaved = bank.Save().Result;
        // It has the time it was made as its version
        var loose = Path.Join(temp, "project", "param", "gameparam", "gameparam_dlc2.parambnd.dcx");
        if (File.Exists(loose))
        {
            var binder = BND4.Read(File.ReadAllBytes(loose));
            binder.Version = "";
            File.WriteAllBytes(loose, binder.Write());
        }
        if (!isSaved && !one.IsWrong)
            throw new Exception($"{one.Name} wasn't saved");
        var saved = Read(temp).Where(f => !f.Key.EndsWith(".prev") && inputs.GetValueOrDefault(f.Key) != f.Value).ToDictionary();
        var again = Open(one.Game, temp).Handler.ParamData;
        return new
        {
            one.Game,
            Settings = one.Settings.ToDictionary(s => s.Key, s => s.Value is Enum ? (int)s.Value : s.Value),
            one.IsWrong,
            Files = inputs,
            Loaded = loaded,
            Edits = edits,
            Saved = saved,
            LoadedAgain = Dump(again.PrimaryBank, again.VanillaBank)
        };
    }

    private static ProjectEntry Open(ProjectType game, string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Handler = new ProjectEditorHandler(entry);
        var data = entry.Handler.ParamData = new ParamData(entry);
        data.SetupParamDefs().Wait();
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.VanillaBank = new("Vanilla", entry, entry.VFS.VanillaFS);
        data.PrimaryBank.Load().Wait();
        data.VanillaBank.Load().Wait();
        if (game == ProjectType.ER && CFG.Current.ParamEditor.ParamEditor_Stripped_Row_Name_Load_ER
            || game is ProjectType.DS2 or ProjectType.DS2S && CFG.Current.ParamEditor.ParamEditor_Stripped_Row_Name_Load_DS2)
            StudioCore.Editors.ParamEditor.RowNameHelper.RowNameRestore(entry);
        data.RefreshAllParamDiffCaches(false);
        return entry;
    }

    private static object Dump(StudioCore.Editors.ParamEditor.ParamBank bank, StudioCore.Editors.ParamEditor.ParamBank vanilla) => new
    {
        Params = bank.Params.OrderBy(p => p.Key, StringComparer.Ordinal).Select(p => new
        {
            Name = p.Key,
            Type = p.Value.ParamType,
            Rows = p.Value.Rows.Select(r => $"{r.ID}:{r.Name}").ToArray(),
            Data = Hash(p.Value.Rows.SelectMany(r => r.GetRawData())),
            Changed = bank.VanillaDiffCache.TryGetValue(p.Key, out var rows) ? p.Value.Rows.Select((row, index) => (row, index)).Where(r => rows.Contains(r.row)).Select(r => r.index).ToArray() : []
        }).ToArray(),
        Stays = bank.StayParams.ToDictionary(p => p.Key, p => Convert.ToHexString(p.Value.Write())),
        VanillaCount = vanilla.Params.Count
    };

    private static string Hash(IEnumerable<byte> data) => data.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    private static void Put(string path, byte[] data)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        File.WriteAllBytes(path, data);
    }

    private static SortedDictionary<string, string> Read(string folder) => new(Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(folder, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f))), StringComparer.Ordinal);

    private static byte[] Build(ProjectType game, Source source, string defs, bool isProject)
    {
        // "the version it says/the version of the rows"
        var versions = source.Version.Split('/');
        var rowVersion = ulong.TryParse(versions[^1], out var number) ? number : 0;
        if (source.Kind == "loose")
        {
            var param = (Param)Entry(game, source.Entries[0], defs, ulong.MaxValue, isProject);
            return param.Write(Enum.Parse<DCXType>(source.Compression));
        }
        var files = source.Entries.Select((text, index) =>
        {
            var name = text.Split(':')[0];
            var file = Entry(game, text, defs, rowVersion, isProject);
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}{(Path.HasExtension(name) ? "" : ".param")}", file is Param param ? param.Write() : (byte[])file);
        }).Append(new BinderFile(Binder.FileFlags.Flag1, 999, "N:/GAME/data/param/other.bin", Encoding.ASCII.GetBytes("not a param"))).ToList();
        if (source.Kind == "bnd3")
            return new BND3 { Files = files, Version = versions[0] }.Write(Enum.Parse<DCXType>(source.Compression));
        var binder = new BND4 { Files = files, Version = versions[0] };
        if (source.Kind == "bnd4")
            return binder.Write(source.Compression == null ? DCXType.None : Enum.Parse<DCXType>(source.Compression));
        var iv = new byte[16];
        switch (game)
        {
            case ProjectType.DS3: binder.Compression = DCXType.DCX_DFLT_10000_44_9; return SFUtil.EncryptDS3Regulation(binder, iv);
            case ProjectType.ER: binder.Compression = DCXType.DCX_ZSTD; return SFUtil.EncryptERRegulation(binder, iv);
            case ProjectType.NR: binder.Compression = DCXType.DCX_ZSTD; return SFUtil.EncryptNightreignRegulation(binder, iv);
            case ProjectType.AC6: binder.Compression = DCXType.DCX_DFLT_11000_44_9_15; return SFUtil.EncryptAC6Regulation(binder, iv);
            default:
                var start = Enumerable.Range(1, 11).Select(i => (byte)i).ToArray();
                byte[] counter = [0x80, .. start, 0, 0, 0, 1];
                return [.. start, .. new byte[21], .. CryptographyUtility.EncryptAesCtr(binder.Write(), Keys.DS2_REGULATION_KEY, counter)];
        }
    }

    /// <summary>Shows what C# couldn't load or save. The entries named "Unknown" are meant to fail.</summary>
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

    /// <summary>A param with five rows of random bytes, two of them with one ID. That of a project has a changed and a new row.</summary>
    private static object Entry(ProjectType game, string text, string defs, ulong version, bool isProject)
    {
        var (name, file) = (text.Split(':')[0], text.Split(':')[1]);
        var type = file.Contains('!') ? file.Split('!')[1] : null;
        var def = PARAMDEF.XmlDeserialize(Path.Join(defs, $"{file.Split('!')[0]}.xml"), true);
        var random = new Random(name.Sum(c => c));
        if (name.EndsWith(".stayparam"))
        {
            // Small enough for a float not to be NaN
            var size = (int)new Param(def, false, ulong.MaxValue).RowSize;
            var stay = new byte[size];
            random.NextBytes(stay);
            for (var i = 3; i < size; i += 4)
                stay[i] = 0;
            return stay;
        }
        var isOld = game is ProjectType.DES or ProjectType.DS1 or ProjectType.DS1R;
        var param = new Param(def, game == ProjectType.DES, version)
        {
            Format2D = game switch
            {
                ProjectType.DES or ProjectType.DS1 or ProjectType.DS1R => Param.FormatFlags1.None,
                ProjectType.DS2 => Param.FormatFlags1.Flag01 | Param.FormatFlags1.IntDataOffset,
                ProjectType.DS2S => Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset,
                _ => Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType
            },
            Format2E = isOld ? Param.FormatFlags2.None : Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = isOld ? (byte)0 : (byte)203
        };
        foreach (var id in isProject ? new[] { 100, 100, 200, 300, 400, 500 } : [100, 100, 200, 300, 500])
        {
            var row = new Param.Row(id, id == 300 ? null : $"{name} {param.Rows.Count}", param);
            var bytes = new byte[param.RowSize];
            new Random(id + param.Rows.Count(r => r.ID == id) + name.Length).NextBytes(bytes);
            if (isProject && id == 300)
                bytes[^1] ^= 0x10;
            row.SetRawData(bytes);
            param.AddRow(row);
        }
        param.ParamType = type ?? param.ParamType;
        return param;
    }
}
