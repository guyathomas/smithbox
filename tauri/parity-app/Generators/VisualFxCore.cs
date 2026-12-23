using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.FxEditor;
using StudioCore.Editors.FxEditor.Model;
using System.Buffers.Binary;
using System.Reflection;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.VisualFxCoreFixtures;

/// <summary>
/// Small projects of every game: the effects that C# finds in their binders, changes to them, and the binders C# writes
/// when it saves. Also single binders with random changes, and files made for them of what a user imports.
/// </summary>
public sealed class VisualFxCore : IFixtureGenerator
{
    public string Crate => "ed-fx";

    /// <summary>The effects of the tests of sb-fx.</summary>
    private static string Samples;

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(VisualFxCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Samples = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-fx", "tests", "fixtures"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        // The effects of the tests aren't whole enough for the games, and another package checks for that
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));

        foreach (var one in Cases())
        {
            var temp = Directory.CreateTempSubdirectory("VisualFxCore").FullName;
            try
            {
                Console.Error.WriteLine($"-- {one.Name}");
                var run = new Run(one, temp);
                one.Steps(run);
                fixtures.Json($"core/{one.Name}.json", new { one.Game, run.Files, run.Found, run.Steps });
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
        fixtures.Json("core/binders_ffx.json", FfxCases());
        fixtures.Json("core/binders_fxr3.json", Fxr3Cases());
        fixtures.Json("core/resources.json", ResourceCases());
        fixtures.Json("core/imports.json", ImportCases());
    }

    // ---- Projects ----

    /// <summary>
    /// A binder. Each file is "id name content", where the content is one of:
    /// "=sample" an effect with the id in its name, "+sample" one as it is, "~format" a TPF with a texture,
    /// "#kind:id=fill,..." a table with records, "@text" or "$size" some bytes.
    /// </summary>
    private sealed record Source(string Path, string Kind, DCXType Compression, string[] Files);

    private sealed record Case(string Name, ProjectType Game, Source[] InGame, Source[] InProject, Action<Run> Steps)
    {
        public string Aliases;
    }

    private const DCXType Dcx24 = DCXType.DCX_DFLT_10000_24_9, Dcx44 = DCXType.DCX_DFLT_10000_44_9, Dcx11 = DCXType.DCX_DFLT_11000_44_9;

    /// <summary>Files of one kind in a folder, with ids in a row: "name content".</summary>
    private static string[] Row(int first, string folder, params string[] files) => files.Select((file, index) => $"{first + index} {folder}{file}").ToArray();

    private static Source DesBinder(string name, bool isCompressed, params string[][] files) =>
        new($"sfx/ds_sfxbnd_{name}.ffxbnd{(isCompressed ? ".dcx" : "")}", "bnd3be", isCompressed ? DCXType.DCX_EDGE : DCXType.None, files.SelectMany(f => f).ToArray());

    private static IEnumerable<Case> Cases() => [.. DesCases(), .. Ds1Cases(), .. Ds2Cases(), .. NewerCases()];

    private static IEnumerable<Case> DesCases()
    {
        const string main = @"N:\DES\Main\Effect\", effect = @"N:\DES\sfx\effect\", tex = @"N:\DES\sfx\tex\", model = @"N:\DES\sfx\model\";
        // The main binder is numbered by position, and has effects that differ from those with the same id elsewhere
        string[] inMain = [.. Row(0, main, "f0000030.ffx =des_random1.bin", "f0000040.ffx =des_random2.bin", "f0000700.ffx =des_type41.bin"), .. Row(3, tex, "s0003.tpf ~ps3", "s0004.tpf ~ps3")];
        string[] common = [$"30 {effect}f0000030.ffx =des_random2.bin", $"40 {effect}f0000040.ffx =des_random2.bin", $"65 {effect}f0000065.ffx =des_v4.bin", $"100000 {effect}f0100000.ffx =des_v3.bin"];
        string[] m01 = [$"30 {effect}f0000030.ffx =des_random2.bin", $"500 {effect}f0000500.ffx =des_random5.bin"];
        string[] resources = Row(0, tex, "s0003.tpf ~ps3", "s0010.tpf ~ps3", "s0011_n.tpf ~ps3").Concat(Row(3, model, "s0010.flver $40", "s0012.flver $41")).ToArray();
        Source[] game =
        [
            DesBinder("main", true, inMain), DesBinder("main", false, inMain),
            DesBinder("commoneffects", true, common), DesBinder("commoneffects", false, common),
            DesBinder("m01", true, m01), DesBinder("commonresources", true, resources), DesBinder("commonresources", false, resources)
        ];
        const string commonPath = "/sfx/ds_sfxbnd_commoneffects.ffxbnd.dcx", mainPath = "/sfx/ds_sfxbnd_main.ffxbnd.dcx", m01Path = "/sfx/ds_sfxbnd_m01.ffxbnd.dcx";
        yield return new("des_change", ProjectType.DES, game, [], run =>
        {
            run.Put(30, "des_random3.bin");
            run.Save();
            // One of the versions
            run.Put(30, "des_random6.bin", version: 1);
            run.Put(65, "des_random9.bin");
            run.Save();
            // Back to the content of the game
            run.Put(65, "des_v4.bin");
            run.Save();
        }) { Aliases = """[{"ID":"30","Name":"Fire"},{"ID":" 65 ","Name":"名"},{"ID":"x","Name":"-"},{"ID":"9999999999","Name":"-"}]""" };
        yield return new("des_files", ProjectType.DES, game, [DesBinder("m01", true, [.. m01[..1], $"501 {effect}f0000501.ffx =des_random3.bin", $"500 {effect}f0000500.ffx =des_random8.bin"])], run =>
        {
            run.New(50, "des_random3.bin", 30, commonPath, mainPath, m01Path);
            run.New(600, "des_v3.bin", 0, m01Path);
            run.Delete(700);
            run.Save();
            // Both versions of it
            run.Delete(30);
            run.Save();
            run.Restore(30);
            run.Restore(700);
            run.Save();
            run.Renumber(65, 45);
            run.Move(40, 0, commonPath, m01Path);
            run.Save();
            run.Delete(45);
            run.New(45, "des_random5.bin", 0, commonPath);
            run.Save();
        });
        yield return new("des_resources", ProjectType.DES, game, [], run =>
        {
            run.Stage("texture", 5, null, "~ps3", 30);
            run.Stage("model", 12, null, "$30", 500);
            run.Stage("anibnd", 13, null, "$31", 65);
            run.Save();
            run.Stage("texture", 3, null, "~ps3b", 500);
            run.Put(500, "des_random8.bin");
            run.Save();
        });
        yield return new("des_missing", ProjectType.DES, [DesBinder("commoneffects", true, common)], [], run =>
        {
            run.Put(65, "des_random9.bin");
            run.New(1, "des_random3.bin", 0, commonPath);
            run.Save();
        });
    }

    private static IEnumerable<Case> Ds1Cases()
    {
        const string sfx = @"N:\FRPG\Effect_win32\", tex = @"N:\FRPG\Tex_win32\", model = @"N:\FRPG\Model_win32\";
        foreach (var (game, format, kind, compression, extension) in new[]
            { (ProjectType.DS1, "ds1", "bnd3", DCXType.None, ""), (ProjectType.DS1R, "ds1r", "bnd3", Dcx24, ".dcx") })
        {
            string[] Common(string changed) =>
            [
                .. Row(0, sfx, $"f0000001.ffx +{format}_small.bin", $"f0000021.ffx +{changed}", $"f0001000.ffx +{format}_loop.bin", $"f0012000.ffx +{format}_bare.bin"),
                .. Row(100000, tex, "s00005.tpf ~dxt1", "s00028.tpf ~dxt5", "s00028_n.tpf ~dxt1"), .. Row(200000, model, "s00300.flver $30")
            ];
            Source[] files =
            [
                new($"sfx/FRPG_SfxBnd_CommonEffects.ffxbnd{extension}", kind, compression, Common($"{format}_graph1.bin")),
                new($"sfx/FRPG_SfxBnd_m10.ffxbnd{extension}", kind, compression, Row(0, sfx, $"f0000001.ffx +{format}_small.bin", $"f0010000.ffx +{format}_graph0.bin"))
            ];
            var commonPath = $"/sfx/FRPG_SfxBnd_CommonEffects.ffxbnd{extension}";
            var m10Path = $"/sfx/FRPG_SfxBnd_m10.ffxbnd{extension}";
            yield return new(format, game, files, game == ProjectType.DS1 ? [] : [files[0] with { Files = Common($"{format}_called.bin") }], run =>
            {
                run.Put(1, $"{format}_loop.bin");
                run.Delete(1000);
                run.New(1001, $"{format}_graph1.bin", 21, commonPath, m10Path);
                run.Save();
                run.Move(10000, 0, commonPath);
                run.New(1000, $"{format}_small.bin", 0, m10Path);
                run.Stage("texture", 6, null, "~dxt1", 1);
                run.Stage("model", 6, null, "$20", 10000);
                run.Save();
                run.Stage("anibnd", 6, null, "$20", 1);
                run.Delete(1000);
                run.Save();
            });
        }

        const string bb = @"N:\SPRJ\Effect_ps4\", bbTex = @"N:\SPRJ\Tex_ps4\", bbModel = @"N:\SPRJ\Model_ps4\";
        Source[] bloodborne =
        [
            new("sfx/frpg_sfxbnd_commoneffects.ffxbnd.dcx", "bnd4", Dcx44, [.. Row(0, bb, "f000000010.fxr +bb_small.bin", "f000000020.fxr +bb_graph0.bin", "f000100000.fxr +bb_shared.bin"),
                .. Row(100000, bbTex, "s00001.tpf ~ps4", "s00002.tpf ~ps4"), .. Row(200000, bbModel, "s00001.flver $33")]),
            new("sfx/frpg_sfxbnd_m21.ffxbnd.dcx", "bnd4", Dcx44, Row(0, bb, "f000000010.fxr +bb_small.bin", "f021000000.fxr +bb_graph1.bin"))
        ];
        yield return new("bb", ProjectType.BB, bloodborne, [], run =>
        {
            run.Put(10, "bb_called.bin");
            run.New(21, "bb_small.bin", 20, "/sfx/frpg_sfxbnd_commoneffects.ffxbnd.dcx", "/sfx/frpg_sfxbnd_m21.ffxbnd.dcx");
            run.Delete(20);
            run.Stage("model", 2, null, "$12", 21);
            run.Stage("anibnd", 2, null, "$13", 10);
            run.Save();
            run.Restore(20);
            run.Delete(21000000);
            run.Move(10, 0, "/sfx/frpg_sfxbnd_m21.ffxbnd.dcx");
            run.Stage("texture", 7, null, "~dxt1", 10);
            run.Save();
        });
    }

    private static IEnumerable<Case> Ds2Cases()
    {
        const string ffx = @"N:\DS2\effect\", tex = @"N:\DS2\tex\", model = @"N:\DS2\model\";
        const string parameter = "#sfxp:10=1,20=1,30=2,5000=3", debug = "#sfxd:10=1,30=1,5000=1";
        foreach (var game in new[] { ProjectType.DS2, ProjectType.DS2S })
        {
            var isScholar = game == ProjectType.DS2S;
            string[] tables = ["50000 sfxParameter.sfxparam " + parameter, "50001 sfxDebugParameter.sfxparam " + debug];
            string[] common = [.. Row(0, ffx, "f0000010.ffx =ds2_random1.bin", "f0000020.ffx =ds2_random2.bin", "f0000030.ffx =ds2_random3.bin"), .. tables];
            string[] appended = [.. Row(0, ffx, "f0000040.ffx =ds2_random4.bin", "f0000050.ffx =ds2_random5.bin", "f0000040.ffx =ds2_random4.bin"), "50000 sfxParameter.sfxparam #sfxp:10=1,40=9"];
            string[] resources =
            [
                $"10 {tex}s000010.tpf ~dxt1", $"14 {tex}s000014.tpf ~dxt5", $"264 {tex}s000014_n.tpf ~dxt1", $"270 {tex}s000020_n.tpf ~dxt1", $"1260 {model}s000010.flv $20", $"1270 {model}s000020.flv $21"
            ];
            Source[] files =
            [
                new("sfx/sfx9999.ffxbnd.dcx", "bnd4", Dcx24, common), new("sfx/sfx9999.ffxbnd", "bnd4", DCXType.None, common),
                new("sfx/sfx9999res.ffxbnd", "bnd4", DCXType.None, resources),
                new("sfx/sfx5035.ffxbnd.dcx", "bnd4", Dcx24, Row(0, ffx, "f0000010.ffx =ds2_random1.bin", "f0005000.ffx =ds2_random6.bin")),
                new("sfx/sfx5035res.ffxbnd", "bnd4", DCXType.None, Row(0, tex, "s005000.tpf ~dxt1", "s005001.tpf ~dxt1")),
                .. isScholar ? new[] { new Source("sfx/sfx9999_Append.ffxbnd.dcx", "bnd4", Dcx24, appended) } : []
            ];
            var name = game.ToString().ToLowerInvariant();
            const string commonPath = "/sfx/sfx9999.ffxbnd.dcx", mapPath = "/sfx/sfx5035.ffxbnd.dcx", appendPath = "/sfx/sfx9999_Append.ffxbnd.dcx";
            yield return new($"{name}_tables", game, files, [], run =>
            {
                run.New(25, "ds2_random8.bin", 30, commonPath);
                run.New(26, "ds2_random8.bin", 0, mapPath);
                run.Delete(5000);
                run.Save();
                run.Restore(5000);
                run.Save();
                run.Renumber(30, 31);
                run.Delete(10);
                run.New(10, "ds2_random9.bin", 0, commonPath);
                run.Save();
                run.Delete(26);
                run.NewWithRecord(27, "ds2_random9.bin", "SFXPARAMETER.sfxparam", commonPath);
                run.Save();
            });
            yield return new($"{name}_files", game, files, isScholar ? [files[^1]] : [files[0] with { Files = [.. common[..1], .. Row(1, ffx, "f0000021.ffx =ds2_random2.bin", "f0000030.ffx =ds2_random0.bin"), .. tables] }], run =>
            {
                if (isScholar)
                {
                    // Twice in one binder
                    run.Put(40, "ds2_random9.bin");
                    run.Delete(50);
                    run.Save();
                    run.Delete(40);
                    run.Move(20, 0, commonPath, appendPath);
                }
                run.Put(10, "ds2_random10.bin");
                run.Put(30, "ds2_random3.bin");
                run.Stage("texture", 20, null, "~dxt1", 30);
                run.Stage("model", 14, null, "$14", 30);
                run.Stage("texture", 5002, null, "~dxt1", 5000);
                run.Stage("anibnd", 7, null, "$14", 5000);
                run.Save();
                run.StageFile("texture", "s000021_N", "s000021_N.tpf", "~dxt5", "/sfx/sfx9999res.ffxbnd");
                run.StageFile("texture", "s000022_x", "s000022_x.tpf", "~dxt5", "/sfx/sfx9999res.ffxbnd", "/sfx/sfx5035res.ffxbnd");
                run.Save();
            });
        }
    }

    private static IEnumerable<Case> NewerCases()
    {
        const string ds3 = @"N:\FDP\sfx\effect\", ds3Tex = @"N:\FDP\sfx\tex\", ds3Model = @"N:\FDP\sfx\model\";
        Source Ds3(string name, params string[][] files) => new($"sfx/frpg_sfxbnd_{name}.ffxbnd.dcx", "bnd4", Dcx44, files.SelectMany(f => f).ToArray());
        Source[] files3 =
        [
            Ds3("commoneffects_effect", Row(0, ds3, "f000000010.fxr =small_DS3.fxr", "f000000020.fxr =empty_DS3.fxr", "f000000030.fxr =rich_DS3.fxr")),
            Ds3("commoneffects_resource", Row(0, ds3Tex, "s00010.tpf ~bc7", "s00010_n.tpf ~dxt5", "s00011.tpf ~bc7"), Row(3, ds3Model, "s00010.flver $18")),
            Ds3("m30_effect", Row(0, ds3, "f000000010.fxr =small_DS3.fxr", "f030000000.fxr =empty_DS3.fxr")),
            Ds3("m30_resource", Row(0, ds3Tex, "s30000.tpf ~bc7"))
        ];
        const string common3 = "/sfx/frpg_sfxbnd_commoneffects_effect.ffxbnd.dcx", m30 = "/sfx/frpg_sfxbnd_m30_effect.ffxbnd.dcx";
        yield return new("ds3", ProjectType.DS3, files3, [Ds3("m30_effect", Row(0, ds3, "f000000010.fxr =rich_DS3.fxr", "f030000000.fxr =small_DS3.fxr", "f030000001.fxr =empty_DS3.fxr"))], run =>
        {
            run.Put(10, "rich_DS3.fxr");
            run.Move(30000001, 0, common3, m30);
            run.Delete(20);
            run.New(20, "small_DS3.fxr", 0, m30);
            run.Save();
            run.Renumber(30, 5);
            run.Stage("texture", 12, "n", "~bc7", 10);
            run.Stage("model", 30001, null, "$19", 30000000);
            run.Stage("anibnd", 30001, null, "$17", 10);
            run.Save();
            run.Put(30000000, "empty_DS3.fxr");
            run.Move(10, 0, m30);
            run.Save();
        });

        const string sdt = @"N:\NTC\sfx\effect\", sdtTex = @"N:\NTC\sfx\tex\";
        yield return new("sdt", ProjectType.SDT,
        [
            new("sfx/sfxbnd_commoneffects.ffxbnd.dcx", "bnd4", Dcx11, [.. Row(0, sdt, "f000000100.fxr =small_SDT.fxr", "f000000200.fxr =empty_SDT.fxr", "f000000300.fxr =empty_SDT.fxr"), .. Row(100000, sdtTex, "s00100.tpf ~bc7")]),
            new("sfx/sfxbnd_m10.ffxbnd.dcx", "bnd4", Dcx11, Row(0, sdt, "f000000100.fxr =small_SDT.fxr"))
        ], [], run =>
        {
            run.Put(200, "rich_SDT.fxr");
            run.New(150, "small_SDT.fxr", 0, "/sfx/sfxbnd_m10.ffxbnd.dcx");
            run.Delete(100);
            run.Stage("texture", 101, null, "~bc7", 150);
            run.Stage("model", 101, null, "$20", 200);
            run.Save();
            run.Restore(100);
            run.Save();
        });

        const string er = @"N:\GR\sfx\effect\", tex = @"N:\GR\sfx\tex\", model = @"N:\GR\sfx\model\", hkx = @"N:\GR\sfx\hkx\", list = @"N:\GR\sfx\ResourceList\";
        const string commonEr = "/sfx/sfxbnd_commoneffects.ffxbnd.dcx", m10 = "/sfx/sfxbnd_m10.ffxbnd.dcx", c2040 = "/sfx/sfxbnd_c2040.ffxbnd.dcx";
        Source Er(string path, DCXType compression, params string[][] files) => new(path[1..], "bnd4", compression, files.SelectMany(f => f).ToArray());
        string[] effectsEr = Row(0, er, "f000000300.fxr =small_ER.fxr", "f000000301.fxr =empty_ER.fxr", "f000000310.fxr =shared_ER.fxr");
        string[] listsEr = Row(400000, list, @"f000000300.ffxreslist @s00300_a.tif\r\nS00301_a.TIF\r\n", "f000000301.ffxreslist @", @"f000000310.ffxreslist @s1_a.tif\r\n\r\ns2_n.tif");
        string[] texturesEr = Row(100000, tex, "s00300_a.tpf ~bc7", "s00300_n.tpf ~dxt5", "s00301_a.tpf ~bc7");
        Source[] filesEr =
        [
            Er(commonEr, Dcx44, effectsEr, texturesEr, Row(200000, model, "s00300.flver $17"), Row(300000, hkx, "s00300.anibnd $16"), listsEr),
            Er(m10, Dcx44, Row(0, er, "f000000300.fxr =small_ER.fxr", "f010000000.fxr =modifiers_ER.fxr"), Row(400000, list, @"f000000300.ffxreslist @s00300_a.tif\r\n", "f010000000.ffxreslist @x")),
            Er(c2040, Dcx44, Row(0, er, "f000000300.fxr =small_ER.fxr"))
        ];
        yield return new("er_change", ProjectType.ER, filesEr, [Er(m10, Dcx44, Row(0, er, "f000000300.fxr =small_ER.fxr", "f010000000.fxr =bounds_1_1.fxr", "f010000001.fxr =empty_ER.fxr"))], run =>
        {
            run.Put(300, "rich_ER.fxr");
            run.Save();
            run.Put(301, "small_ER.fxr");
            run.Put(10000000, "modifiers_ER.fxr");
            run.SaveOnly(10000000);
            run.List(310, @"s9_a.tif\r\n");
            run.Put(310, "shared_ER.fxr");
            run.Save();
            run.Put(310, "small_ER.fxr");
            run.Reload(310);
            run.Save();
        }) { Aliases = """[{"ID":"300","Name":"Embers"},{"ID":"310","Name":""},{"ID":"300","Name":"twice"}]""" };
        yield return new("er_files", ProjectType.ER, filesEr, [], run =>
        {
            run.New(305, "small_ER.fxr", 300, commonEr, m10, c2040);
            run.NewWithListOf(306, "shared_ER.fxr", 310, commonEr, m10);
            run.Delete(301);
            run.Delete(10000000);
            run.New(301, "mixed_ER.fxr", 0, m10);
            run.Save();
            run.Move(300, 0, commonEr);
            run.Restore(10000000);
            run.Renumber(310, 311);
            run.Save();
            run.Delete(306);
            run.Save();
            run.Restore(306);
            run.Move(306, 0, c2040);
            run.Save();
        });
        yield return new("er_resources", ProjectType.ER, filesEr, [], run =>
        {
            run.Stage("texture", 302, "n", "~bc7", 300);
            run.Stage("texture", 302, null, "~bc7", 10000000);
            run.Stage("model", 302, null, "$20", 10000000);
            run.Stage("anibnd", 302, null, "$20", 301);
            // Replaces the first, and is taken back
            run.Stage("texture", 302, "n", "~dxt5", 310);
            run.Unstage("texture", "s00302_a");
            run.Save();
            run.Stage("texture", 300, "", "~dxt5", 300);
            run.StageFile("model", "s00300", "S00300.FLVER", "$9", commonEr);
            run.StageFile("texture", "other", "other.tpf", "$9", m10);
            run.Save();
        });
        yield return new("er_missing", ProjectType.ER, [filesEr[0], filesEr[2], new("sfx/sfxbnd_m10.ffxbnd.dcx", "raw", DCXType.None, ["0 x @not a binder"])], [], run =>
        {
            run.Put(300, "empty_ER.fxr");
            run.Save();
            run.AddFile(filesEr[1] with { Path = "sfx/sfxbnd_c9999.ffxbnd.dcx", Files = [.. Row(0, er, "f000000300.fxr =empty_ER.fxr", "f000000301.fxr =rich_ER.fxr", "f000099990.fxr =empty_ER.fxr"), $"100000 {tex}s99990_a.tpf ~bc7", $"400000 {list}f000099990.ffxreslist @y"] });
            run.Put(99990, "small_ER.fxr");
            run.Save();
        });

        yield return new("ac6", ProjectType.AC6,
        [
            Er(commonEr, DCXType.DCX_DFLT_11000_44_9_15, Row(0, er, "f000000100.fxr =small_AC6.fxr", "f000000101.fxr =empty_AC6.fxr"), Row(100000, tex, "s00100_a.tpf ~bc7"), Row(400000, list, "f000000100.ffxreslist @a", "f000000101.ffxreslist @b")),
            Er("/sfx/sfxbnd_c0000.ffxbnd.dcx", DCXType.DCX_DFLT_11000_44_9_15, Row(0, er, "f000000100.fxr =small_AC6.fxr"), Row(400000, list, "f000000100.ffxreslist @a"))
        ], [], run =>
        {
            run.Put(101, "rich_AC6.fxr");
            run.Renumber(100, 99);
            run.Stage("texture", 105, "a", "~bc7", 101);
            run.Save();
        });
        yield return new("nr", ProjectType.NR,
        [
            Er(commonEr, DCXType.DCX_ZSTD, Row(0, er, "f000000100.fxr =small_NR.fxr", "f000000101.fxr =empty_NR.fxr"), Row(100000, tex, "s00100_a.tpf ~bc7"), Row(400000, list, "f000000100.ffxreslist @a", "f000000101.ffxreslist @b")),
            Er(c2040, DCXType.DCX_ZSTD, Row(0, er, "f000000100.fxr =small_NR.fxr"))
        ], [], run =>
        {
            run.Put(101, "rich_NR.fxr");
            run.New(103, "shared_NR.fxr", 101, c2040, commonEr);
            run.Delete(100);
            run.Save();
        });
    }

    // ---- Contents ----

    private static byte[] Sample(string name) => File.ReadAllBytes(Path.Join(Samples, name.EndsWith(".fxr") ? "fxr3" : name.StartsWith("des") || name.StartsWith("ds2") ? "ffxdlse" : "fxr1", name));

    private static object ReadEffect(byte[] bytes, string sample) =>
        sample.EndsWith(".fxr") ? FXR.Read(bytes) : sample.StartsWith("des") || sample.StartsWith("ds2") ? FFXDLSE.Read(bytes) : FXR1.Read(bytes);

    private static byte[] Effect(string sample, int id)
    {
        var file = ReadEffect(Sample(sample), sample);
        FfxEffectFile.SetId(file, id);
        return FfxEffectFile.Write(file);
    }

    private static byte[] Content(string name, string text)
    {
        var rest = text[1..];
        return text[0] switch
        {
            '=' => Effect(rest, int.Parse(System.Text.RegularExpressions.Regex.Match(name, @"f(\d+)\.\w+$").Groups[1].Value)),
            '+' => Sample(rest),
            '~' => Texture(Path.GetFileNameWithoutExtension(name.Replace('\\', '/')), rest),
            '#' => Table(rest),
            '@' => Encoding.ASCII.GetBytes(rest.Replace("\\r\\n", "\r\n")),
            _ => Enumerable.Range(0, int.Parse(rest)).Select(i => (byte)(i * 7 + name.Length)).ToArray(),
        };
    }

    /// <summary>A DDS with a picture of 4x4 pixels.</summary>
    private static byte[] Dds(string format)
    {
        var is10 = format == "bc7";
        var block = format is "dxt1" ? 8 : format is "rgba" ? 64 : 16;
        var data = new byte[(is10 ? 148 : 128) + block];
        void Put(int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), value);
        Encoding.ASCII.GetBytes("DDS ").CopyTo(data, 0);
        foreach (var (at, value) in new[] { (4, 124u), (8, 0x1007u), (12, 4u), (16, 4u), (20, (uint)block), (28, 1u), (76, 32u), (80, 4u), (108, 0x1000u) })
            Put(at, value);
        if (format == "rgba")
            foreach (var (at, value) in new[] { (80, 0x41u), (88, 32u), (92, 0xFF0000u), (96, 0xFF00u), (100, 0xFFu), (104, 0xFF000000u) })
                Put(at, value);
        else
            Encoding.ASCII.GetBytes(is10 ? "DX10" : format.ToUpperInvariant()).CopyTo(data, 84);
        if (is10)
            foreach (var (at, value) in new[] { (128, 98u), (132, 3u), (140, 1u) })
                Put(at, value);
        for (var i = data.Length - block; i < data.Length; i++)
            data[i] = (byte)(i * 13);
        return data;
    }

    private static byte[] Texture(string name, string format)
    {
        var (platform, dds, number) = format switch
        {
            "ps3" => (TPF.TPFPlatform.PS3, "dxt1", 0),
            "ps3b" => (TPF.TPFPlatform.PS3, "dxt5", 5),
            "dxt1" => (TPF.TPFPlatform.PC, "dxt1", 0),
            "dxt5" => (TPF.TPFPlatform.PC, "dxt5", 5),
            "rgba" => (TPF.TPFPlatform.PC, "rgba", 9),
            // The number isn't what the program would choose, so that it must be from a file of the game
            "ps4" => (TPF.TPFPlatform.PS4, "dxt1", 1),
            _ => (TPF.TPFPlatform.PC, "bc7", 107)
        };
        var tpf = new TPF { Platform = platform, Encoding = 2, Flag2 = 3 };
        tpf.Textures.Add(new TPF.Texture(name, (byte)number, 0, Dds(dds), platform));
        return tpf.Write();
    }

    /// <summary>"sfxp:id=fill,..."</summary>
    private static byte[] Table(string text)
    {
        var (magic, records) = (text[..4], text[5..].Split(',', StringSplitOptions.RemoveEmptyEntries).Select(r => r.Split('=')).ToList());
        var size = magic == "sfxp" ? 64 : 8;
        var data = new byte[32 + records.Count * size];
        Encoding.ASCII.GetBytes(magic).CopyTo(data, 0);
        data[4] = 1;
        BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(8), records.Count);
        BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(12), 32);
        foreach (var (record, index) in records.Select((r, i) => (r, i)))
        {
            var place = data.AsSpan(32 + index * size, size);
            place.Fill(byte.Parse(record[1]));
            BinaryPrimitives.WriteInt32LittleEndian(place, int.Parse(record[0]));
        }
        return data;
    }

    private static byte[] Build(Source source)
    {
        var files = source.Files.Select(text =>
        {
            var (id, name, content) = (text[..text.IndexOf(' ')], text[(text.IndexOf(' ') + 1)..text.IndexOf(' ', text.IndexOf(' ') + 1)], text[(text.IndexOf(' ', text.IndexOf(' ') + 1) + 1)..]);
            return new BinderFile(Binder.FileFlags.Flag1, int.Parse(id), name, Content(name, content));
        }).ToList();
        switch (source.Kind)
        {
            case "raw":
                return files[0].Bytes.ToArray();
            case "bnd4":
                return new BND4 { Files = files, Version = "17C30X17" }.Write(source.Compression);
            default:
                var isBig = source.Kind == "bnd3be";
                return new BND3 { Files = files, Version = "07D7R6", BigEndian = isBig, BitBigEndian = isBig }.Write(source.Compression);
        }
    }

    private static string Hash(ReadOnlySpan<byte> data)
    {
        var hash = 0xcbf29ce484222325UL;
        foreach (var b in data)
            hash = (hash ^ b) * 0x100000001b3UL;
        return hash.ToString("x16")[..12];
    }

    private static void PutFile(string path, byte[] data)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        File.WriteAllBytes(path, data);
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
                Console.Error.WriteLine($"{format(state, error)} {error?.Message}");
        }
        public void Dispose() { }
    }

    // ---- A project with its steps ----

    /// <summary>Does the steps of a case with the C# program, and notes each with what came of it.</summary>
    private sealed class Run
    {
        public readonly SortedDictionary<string, string> Files;
        public readonly string[] Found;
        public readonly List<Dictionary<string, object>> Steps = [];

        private readonly string Folder;
        private readonly ProjectEntry Project;
        private readonly FxBank Bank;
        private readonly Dictionary<int, FxEntry> Gone = [];
        private Dictionary<string, string> Known;
        private List<string> Lines = [];

        public Run(Case one, string folder)
        {
            Folder = folder;
            foreach (var (part, sources) in new[] { ("game", one.InGame), ("project", one.InProject) })
            {
                Directory.CreateDirectory(Path.Join(folder, part));
                foreach (var source in sources)
                    PutFile(Path.Join(folder, part, source.Path), Build(source));
            }
            if (one.Aliases != null)
                PutFile(Path.Join(folder, "project", ".smithbox", "Assets", "Aliases", "Particles.json"), Encoding.UTF8.GetBytes(one.Aliases));
            Files = Read();
            Known = Files.ToDictionary();

            Project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor
                {
                    ProjectName = "Test", ProjectType = one.Game, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game")
                }
            };
            Project.VFS = new ProjectVFS(Project);
            Project.VFS.Initialize();
            Project.Handler = new ProjectEditorHandler(Project);
            Project.Locator = new ProjectFileLocator(Project);
            Project.Locator.Initialize(null, true).Wait();
            Project.Handler.ProjectData = new ProjectData(Project);
            Project.Handler.ProjectData.SetupAliases().Wait();
            var data = Project.Handler.FxData = new FxData(Project);
            if (!data.Setup().Result)
                throw new Exception("The schema wasn't loaded");
            Bank = data.Bank;
            Bank.StartIndexing();
            while (!Bank.IsIndexed)
            {
                Thread.Sleep(1);
                Bank.Update();
            }
            Found = Dump().ToArray();
            Lines = [.. Found];
        }

        private SortedDictionary<string, string> Read() => new(Directory.GetFiles(Folder, "*", SearchOption.AllDirectories)
            .Select(f => (Name: Path.GetRelativePath(Folder, f).Replace('\\', '/'), Path: f))
            .Where(f => !f.Name.EndsWith(".prev") && (!f.Name.Contains("/.smithbox/") || f.Name.EndsWith("Particles.json")))
            .ToDictionary(f => f.Name, f => Convert.ToBase64String(File.ReadAllBytes(f.Path))), StringComparer.Ordinal);

        private void Note(string step, params (string, object)[] values)
        {
            var note = new Dictionary<string, object> { ["Step"] = step };
            foreach (var (name, value) in values)
                if (value != null)
                    note[name] = value;
            Steps.Add(note);
        }

        // ---- What is in the bank ----

        private static string Short(string path) => path["/sfx/".Length..].Replace(".ffxbnd", "");

        private static string Places(IEnumerable<FxBinderRef> places) =>
            string.Join(", ", places.OrderBy(p => p.Binder.Path, StringComparer.OrdinalIgnoreCase).Select(p => $"{Short(p.Binder.Path)}|{p.InternalName}"));

        private string Line(FxEntry entry)
        {
            string HashOf(byte[] packed, int length) => packed == null ? "-" : Hash((byte[])typeof(FxBank).GetMethod("Unpack", BindingFlags.NonPublic | BindingFlags.Static).Invoke(null, [packed, length]));
            var game = entry.Vanilla == FxVanillaState.Modified ? HashOf(entry.VanillaPacked, entry.VanillaLength) : "-";
            var flags = $"{(entry.IsNew ? " new" : "")}{(entry.IsLoaded && entry.IsDirty ? " unsaved" : "")}{(entry.NeedsRecord ? " record" : "")}";
            return $"effect {entry.Id} {entry.Stem} \"{entry.Alias}\" {entry.Vanilla.ToStatus()} {HashOf(entry.Packed, entry.PackedLength)} {game} list {(entry.ResourceList == null ? "-" : Hash(entry.ResourceList))}{flags}"
                + $" in {Places(entry.Binders)} on {Places(entry.OnDisk.Values)}";
        }

        /// <summary>Everything the bank knows, as lines whose order says nothing.</summary>
        private List<string> Dump()
        {
            string[] kinds = ["texture", "model", "anibnd"];
            return
            [
                .. Bank.AllEntries.Select(Line),
                .. Bank.Deleted.Select(e => $"deleted {e.Id}"),
                .. kinds.SelectMany(kind => Bank.IndexFor(kind).Select(r => $"{kind} {r.Key} {Places(r.Value)}")),
                .. Bank.TableBinders.Select(b => $"tables in {Short(b.Path)}"),
                .. Bank.PendingResources.Select(p => $"waiting {p.Kind} {p.Id} {p.Name} {p.FileName} {(p.Replaces ? "replaces" : "adds")} {string.Join(", ", p.Binders.Select(b => Short(b.Path)))}"),
                // What depends on all of it
                $"next {Bank.FreeId(20)} {Bank.StemFor(77)} {Bank.StemFor(1234567890)} {Bank.FreeResourceId()} {(Bank.TypedTextureNames ? "typed" : "plain")}",
                .. kinds.Select(k => $"names {k} {Bank.ResourceStem(k, 17, "n")} {Bank.ResourceStem(k, 1234567, null)}{Bank.ResourceExtension(k)} {Bank.ResourceDigits(k)}"),
                .. Bank.AllEntries.SelectMany(e => e.Binders).Select(b => b.Binder).DistinctBy(b => b.Path).Select(b => $"{Short(b.Path)} has its resources in {Short(Bank.ResourceBinderFor(b).Path)}")
            ];
        }

        /// <summary>The lines that are gone and new since the last time.</summary>
        private string[] Changed()
        {
            var (before, now) = (Lines, Dump());
            Lines = now;
            return [.. before.Except(now).Select(l => "-" + l), .. now.Except(before).Select(l => "+" + l)];
        }

        // ---- Steps ----

        private FxEntry Entry(int id, int version = 0)
        {
            var entry = Bank.Entries[id];
            return version == 0 ? entry : entry.Versions[version];
        }

        /// <summary>
        /// An effect of a test file with this id. In the format of the games that have FXR1 the file goes in the fixture as
        /// it is.
        /// </summary>
        private static (object File, (string, object) Note) New(string sample, int id)
        {
            var file = ReadEffect(Effect(sample, id), sample);
            return (file, file is FXR1 ? ("Bytes", Convert.ToBase64String(FfxEffectFile.Write(file))) : ("Sample", sample));
        }

        public void Put(int id, string sample, int version = 0)
        {
            var (file, note) = New(sample, id);
            var entry = Entry(id, version);
            if (!Bank.Load(entry))
                throw new Exception($"{id} wasn't loaded");
            new FxReplaceEffectAction(Bank, entry, file).Execute();
            Note("put", ("Id", id), ("Version", version), note);
        }

        private FileDictionaryEntry Binder(string path) => Project.Locator.SfxFiles.Entries.First(e => e.Path == path);

        /// <summary>As the dialogs of the effect list name it.</summary>
        private FxBinderRef PlaceIn(string path, string stem)
        {
            var names = Bank.AllEntries.SelectMany(e => e.Binders).ToList();
            var sample = names.FirstOrDefault(p => p.Binder.Path == path) ?? names.First();
            return new(Binder(path), FxBank.SiblingName(sample.InternalName, stem, Bank.EffectExtension));
        }

        private FxEntry Make(int id, object file, params string[] binders)
        {
            var stem = Bank.StemFor(id);
            var entry = new FxEntry
            {
                Id = id,
                NameStem = Bank.IsFfx ? stem : null,
                Binders = binders.Select(p => PlaceIn(p, stem)).OrderBy(b => b.Binder.Path, StringComparer.OrdinalIgnoreCase).ToList(),
                NeedsRecord = Bank.HasEffectTable,
            };
            FxBank.SetLoaded(entry, file);
            return entry;
        }

        /// <summary>With the resource list and the record of another effect, 0 for none.</summary>
        public void New(int id, string sample, int like, params string[] binders)
        {
            var (file, note) = New(sample, id);
            var entry = Make(id, file, binders);
            if (like != 0)
                (entry.ResourceList, entry.RecordFrom) = (Entry(like).ResourceList, like);
            new FxEntryPresenceAction(Bank, [entry], true).Execute();
            Note("new", ("Id", id), ("Like", like), ("Binders", binders), note);
        }

        public void NewWithListOf(int id, string sample, int like, params string[] binders)
        {
            var (file, note) = New(sample, id);
            var entry = Make(id, file, binders);
            entry.ResourceListFrom = like;
            new FxEntryPresenceAction(Bank, [entry], true).Execute();
            Note("new", ("Id", id), ("ListOf", like), ("Binders", binders), note);
        }

        public void NewWithRecord(int id, string sample, string table, string binder)
        {
            var (file, note) = New(sample, id);
            var entry = Make(id, file, binder);
            var record = Enumerable.Repeat((byte)7, 64).ToArray();
            entry.RecordBodies = new(StringComparer.OrdinalIgnoreCase) { [binder] = new(StringComparer.OrdinalIgnoreCase) { [table] = record } };
            new FxEntryPresenceAction(Bank, [entry], true).Execute();
            Note("new", ("Id", id), ("Table", table), ("Record", Convert.ToBase64String(record)), ("Binders", new[] { binder }), note);
        }

        /// <summary>An effect that isn't loaded isn't saved by C# when it is restored or moved, so they are loaded.</summary>
        private void Load(FxEntry entry)
        {
            foreach (var version in entry.AllVersions)
                if (!Bank.Load(version))
                    throw new Exception($"{entry.Id} wasn't loaded");
        }

        public void Delete(int id)
        {
            var entry = Gone[id] = Entry(id);
            Load(entry);
            new FxEntryPresenceAction(Bank, [entry], false).Execute();
            Note("delete", ("Id", id));
        }

        /// <summary>Undoes the last deletion of an effect with this id.</summary>
        public void Restore(int id)
        {
            new FxEntryPresenceAction(Bank, [Gone[id]], false).Undo();
            Note("restore", ("Id", id));
        }

        public void Renumber(int from, int to)
        {
            var source = Gone[from] = Entry(from);
            Load(source);
            var file = FfxEffectFile.Copy(source.File);
            FfxEffectFile.SetId(file, to);
            var entry = Make(to, file, source.Binders.Select(b => b.Binder.Path).ToArray());
            (entry.ResourceList, entry.RecordFrom) = (source.ResourceList, from);
            new FxEntryPresenceAction(Bank, [source], false).Execute();
            new FxEntryPresenceAction(Bank, [entry], true).Execute();
            Note("renumber", ("Id", from), ("To", to));
        }

        public void Move(int id, int version, params string[] binders)
        {
            var entry = Entry(id, version);
            Load(entry);
            var places = binders.Select(path => entry.Binders.FirstOrDefault(b => b.Binder.Path == path) ?? entry.OnDisk.GetValueOrDefault(path) ?? PlaceIn(path, entry.Stem)).ToList();
            new FxMembershipAction(Bank, entry, places).Execute();
            Note("move", ("Id", id), ("Version", version), ("Binders", binders));
        }

        public void List(int id, string text)
        {
            var list = Content("", "@" + text);
            new StudioCore.Editors.FxEditor.FxResourceListAction(Bank, Entry(id), list).Execute();
            Note("list", ("Id", id), ("Bytes", Convert.ToBase64String(list)));
        }

        public void Reload(int id)
        {
            Bank.Reload(Entry(id));
            Note("reload", ("Id", id));
        }

        public void Stage(string kind, int id, string type, string content, int effect)
        {
            var bytes = Content(Bank.ResourceStem(kind, id, type) + ".x", content);
            Bank.StageResource(kind, id, type, bytes, Entry(effect));
            Note("stage", ("Kind", kind), ("Resource", id), ("Type", type), ("Bytes", Convert.ToBase64String(bytes)), ("Id", effect));
        }

        public void StageFile(string kind, string name, string fileName, string content, params string[] binders)
        {
            var bytes = Content(fileName, content);
            Bank.StageMergedResource(kind, name, fileName, bytes, binders.Select(Binder).ToList());
            Note("stageFile", ("Kind", kind), ("Name", name), ("File", fileName), ("Bytes", Convert.ToBase64String(bytes)), ("Binders", binders));
        }

        public void Unstage(string kind, string name)
        {
            Bank.RemovePendingResource(Bank.PendingResource(kind, name));
            Note("unstage", ("Kind", kind), ("Name", name));
        }

        /// <summary>A binder comes to the project.</summary>
        public void AddFile(Source source)
        {
            var data = Build(source);
            PutFile(Path.Join(Folder, "project", source.Path), data);
            var name = Path.GetFileName(source.Path);
            var entry = new FileDictionaryEntry { Path = "/" + source.Path, Folder = "/sfx", Filename = name[..name.IndexOf('.')], Extension = "ffxbnd" };
            Known = Read().ToDictionary();
            Note("addFile", ("Name", "project/" + source.Path), ("Bytes", Convert.ToBase64String(data)), ("LeftOut", Bank.IndexBinder(entry)), ("Index", Changed()));
        }

        public void Save() => Save(null, Bank.DirtyEntries.ToList());

        public void SaveOnly(params int[] ids) => Save(ids, ids.Select(id => Entry(id)).ToList());

        private void Save(int[] ids, List<FxEntry> entries)
        {
            var waiting = Changed();
            var isSaved = Bank.SaveGuarded(entries).Result;
            Bank.Update();
            var files = Read();
            var written = files.Where(f => Known.GetValueOrDefault(f.Key) != f.Value).ToDictionary(f => f.Key, f => Listing(Convert.FromBase64String(f.Value)));
            Known = files.ToDictionary();
            Note("save", ("Ids", ids), ("Waiting", waiting), ("IsSaved", isSaved), ("Written", written), ("Index", Changed()));
        }
    }

    /// <summary>A binder: its compression and a hash of it without that, then its files.</summary>
    private static string[] Listing(byte[] data)
    {
        var compression = DCXType.None;
        var plain = DCX.Is(data) ? DCX.Decompress(data, out compression).ToArray() : data;
        IBinder binder = BND3.Is(plain) ? BND3.Read(plain) : BND4.Read(plain);
        return [$"{compression} {Hash(plain)}", .. binder.Files.Select(Listed)];
    }

    private static string Listed(BinderFile file) => $"{file.ID} {(int)file.Flags} {file.Name} {file.Bytes.Length} {Hash(file.Bytes.Span)}";

    // ---- Single binders ----

    /// <summary>"id name content"</summary>
    private static string Short(BinderFile file) => $"{file.ID} {file.Name} {(FfxEffectTable.IsTable(file.Name) ? Convert.ToHexString(file.Bytes.Span) : Encoding.ASCII.GetString(file.Bytes.Span))}";

    private static string[] Shorts(IEnumerable<BinderFile> files) => files.Select(Short).ToArray();

    private static BinderFile NewFile(Random random, int id, string name) => new(Binder.FileFlags.Flag1, id, name, Encoding.ASCII.GetBytes($"{random.Next(100)}"));

    private static List<object> FfxCases()
    {
        var random = new Random(4127);
        var cases = new List<object>();
        while (cases.Count < 170)
        {
            var files = FfxBinder(random);
            var before = Shorts(files);
            var effects = files.Where(FfxBinders.IsEffect).Select(f => f.Name).ToList();
            string Effect() => effects.Count > 0 && random.Next(6) > 0 ? effects[random.Next(effects.Count)] : $"f{random.Next(30):D7}.ffx";
            string Cased(string name) => random.Next(8) == 0 ? name.ToUpperInvariant() : name;
            var remove = Enumerable.Range(0, random.Next(4)).Select(_ => Cased(Effect())).ToList();
            var add = Enumerable.Range(0, random.Next(4)).Select(_ => random.Next(40)).Select(id => (Name: random.Next(6) == 0 ? Cased(Effect()) : $"a\\f{id:D7}.ffx", Bytes: Encoding.ASCII.GetBytes($"new{id}"), Id: id)).ToList();
            var replace = Enumerable.Range(0, random.Next(3)).Select(i => (Name: Cased(Effect()), Bytes: Encoding.ASCII.GetBytes($"other{i}"))).ToList();
            var hasTables = files.Any(f => FfxEffectTable.IsTable(f.Name));
            var bodies = new Dictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase) { ["PARAMETER.sfxparam"] = Enumerable.Repeat((byte)9, random.Next(3) == 0 ? 8 : 64).ToArray() };
            var adds = Enumerable.Range(0, hasTables ? random.Next(4) : 0).Select(_ => (Id: random.Next(12), FromId: random.Next(-1, 8), Bodies: (IReadOnlyDictionary<string, byte[]>)(random.Next(3) == 0 ? bodies : null))).ToList();
            var removes = Enumerable.Range(0, hasTables ? random.Next(4) : 0).Select(_ => random.Next(12)).ToList();

            var isBnd3 = random.Next(2) == 0;
            var raw = isBnd3 ? new BND3 { Files = files, Version = "1" }.Write(DCXType.None) : new BND4 { Files = files, Version = "1" }.Write(DCXType.None);
            var edit = new FfxBinders.Edit(replace, add, remove) { TableAdds = adds, TableRemoves = removes };
            byte[] plain;
            List<string> missing;
            try
            {
                FfxBinders.Write(raw, edit, out missing, out plain);
            }
            catch (ArgumentOutOfRangeException)
            {
                // It fails to add an effect after it removed all others
                continue;
            }
            IBinder after = isBnd3 ? BND3.Read(plain) : BND4.Read(plain);
            cases.Add(new
            {
                Scheme = FfxBinders.SchemeOf(files).ToString(),
                Files = before,
                Remove = remove,
                Add = add.Select(a => $"{a.Id} {a.Name} {Encoding.ASCII.GetString(a.Bytes)}").ToArray(),
                Replace = replace.Select(a => $"0 {a.Name} {Encoding.ASCII.GetString(a.Bytes)}").ToArray(),
                RecordsToAdd = adds.Select(a => $"{a.Id} {a.FromId} {(a.Bodies == null ? 0 : bodies.First().Value.Length)}").ToArray(),
                RecordsToRemove = removes,
                After = Shorts(after.Files),
                Missing = missing,
                Removed = edit.RemovedRecords.Select(r => $"{r.Key.Id} {r.Key.Table.ToUpperInvariant()} {Convert.ToHexString(r.Value)}").Order(StringComparer.Ordinal).ToArray(),
                Counts = new[] { edit.RecordsAdded, edit.RecordsRemoved },
                Unread = edit.UnreadTables
            });
        }
        return cases;
    }

    private static List<BinderFile> FfxBinder(Random random)
    {
        var extension = random.Next(5) == 0 ? ".fxr" : ".ffx";
        var numbers = Enumerable.Range(0, random.Next(6)).Select(_ => random.Next(30)).ToList();
        if (random.Next(4) > 0)
            numbers = numbers.Distinct().Order().ToList();
        var names = numbers.Select(n => $"{(random.Next(9) == 0 ? "F" : "f")}{(random.Next(9) == 0 ? $"{n:D9}" : $"{n:D7}")}{(random.Next(9) == 0 ? extension.ToUpperInvariant() : extension)}").ToList();
        var others = Enumerable.Range(0, random.Next(4)).Select(i => random.Next(3) == 0 ? $"s{i:D4}.flver" : $"s{i:D4}.tpf").ToList();
        var files = new List<BinderFile>();
        switch (random.Next(4))
        {
            case 0:
                files.AddRange(names.Zip(numbers).Select(n => NewFile(random, n.Second, n.First)));
                files.AddRange(others.Select((name, index) => NewFile(random, 1000 + index, name)));
                break;
            case 1:
                var first = random.Next(3);
                files.AddRange(names.Concat(others).Select((name, index) => NewFile(random, first + index, name)));
                break;
            case 2:
                files.AddRange(names.Select((name, index) => NewFile(random, index + (random.Next(12) == 0 ? 1 : 0), name)));
                files.AddRange(others.Select((name, index) => NewFile(random, (random.Next(3) == 0 ? names.Count : 100000) + index, name)));
                break;
            default:
                files.AddRange(names.Concat(others).OrderBy(_ => random.Next()).Select(name => NewFile(random, random.Next(40), name)));
                break;
        }
        if (random.Next(3) == 0)
        {
            string Records(int size) => string.Join(',', Enumerable.Range(0, 10).Where(_ => random.Next(2) == 0).Select(id => $"{id}={random.Next(3)}"));
            files.Add(new BinderFile(Binder.FileFlags.Flag1, 50000, "parameter.SFXPARAM", Table("sfxp:" + (random.Next(2) == 0 ? "" : "3=1,5=2,6=2"))));
            files.Add(new BinderFile(Binder.FileFlags.Flag1, 50001, "debug.sfxparam", Table("sfxd:" + Records(8))));
            if (random.Next(4) == 0)
                files.Add(new BinderFile(Binder.FileFlags.Flag1, 50002, "broken.sfxparam", new byte[] { 1, 2, 3 }));
        }
        return files;
    }

    private static List<object> Fxr3Cases()
    {
        var random = new Random(77);
        return Enumerable.Range(0, 90).Select(_ =>
        {
            var numbers = Enumerable.Range(0, random.Next(6)).Select(_ => random.Next(12)).ToList();
            var files = numbers.Select((n, index) => NewFile(random, random.Next(10) == 0 ? random.Next(9) : index, $"sfx/effect\\{(random.Next(9) == 0 ? "F" : "f")}{n:D9}.fxr")).ToList();
            files.AddRange(Enumerable.Range(0, random.Next(3)).Select(i => NewFile(random, 100000 + i, $"tex\\s{i:D5}_a.tpf")));
            if (random.Next(3) > 0)
                files.AddRange(numbers.Where(_ => random.Next(5) > 0).Select((n, index) => NewFile(random, 400000 + index, $"list\\f{n:D9}.ffxreslist")).ToList());
            if (random.Next(5) == 0)
                files = files.OrderBy(_ => random.Next()).ToList();
            var before = Shorts(files);
            var binder = new BND4 { Files = files };
            var edits = new List<string>();
            for (var i = random.Next(1, 5); i > 0; i--)
            {
                var number = random.Next(3) > 0 && numbers.Count > 0 ? numbers[random.Next(numbers.Count)] : random.Next(14);
                var (name, stem) = ($"sfx/effect\\f{number:D9}.fxr", $"f{number:D9}");
                if (random.Next(2) == 0)
                {
                    edits.Add($"remove {name} {stem} {(FxBinderOps.RemoveEffectFile(binder, name, stem) ? "true" : "false")}");
                    continue;
                }
                var (copy, content) = (random.Next(2) == 0 ? $"f{random.Next(12):D9}" : null, random.Next(3) == 0 ? "list" : null);
                FxBinderOps.AddEffectFile(binder, name, stem, copy, content == null ? null : Encoding.ASCII.GetBytes(content)).Bytes = Encoding.ASCII.GetBytes("new");
                edits.Add($"add {name} {stem} {copy ?? "-"} {content ?? "-"}");
            }
            var list = $"f{random.Next(12):D9}";
            return (object)new { Files = before, Edits = edits, After = Shorts(binder.Files), Looked = $"{list} {FxBinderOps.ResourceList(binder, list)?.ID ?? -1}" };
        }).ToList();
    }

    private static List<object> ResourceCases()
    {
        var random = new Random(9);
        return Enumerable.Range(0, 220).Select(_ =>
        {
            var files = ResourceBinder(random);
            var before = Shorts(files);
            var adds = new List<string>();
            for (var i = random.Next(1, 4); i > 0; i--)
            {
                var id = random.Next(3) == 0 ? random.Next(3000000) : random.Next(60);
                var extension = new[] { ".tpf", ".tpf", ".flv", ".flver", ".anibnd", ".tpf.dcx", ".x" }[random.Next(7)];
                var folder = extension switch { ".flv" or ".flver" => "model", ".anibnd" => "hkx", _ => "tex" };
                var name = random.Next(20) == 0 ? "odd" + extension : $"s{id:D6}{new[] { "", "", "_n", "_a", "_N" }[random.Next(5)]}{extension}";
                var template = random.Next(3) switch { 0 => null, 1 => $"else/where\\{folder}\\s000001{extension}", _ => "" };
                var isBanded = random.Next(3) == 0;
                FxResourceFiles.AddResourceFile(files, name, Encoding.ASCII.GetBytes($"new{i}"), template, folder, out var full, isBanded);
                adds.Add($"{name}|new{i}|{template ?? "-"}|{folder}|{(isBanded ? "true" : "false")}|{full}");
            }
            return (object)new { Files = before, Adds = adds, After = Shorts(files) };
        }).ToList();
    }

    private static List<BinderFile> ResourceBinder(Random random)
    {
        var files = new List<BinderFile>();
        var separator = random.Next(6) == 0 ? "/" : "\\";
        var root = random.Next(5) == 0 ? "" : $"N:{separator}sfx{separator}";
        string In(string folder, string name) => root == "" && random.Next(2) == 0 ? name : $"{root}{folder}{separator}{name}";
        List<int> Ids(int most) => Enumerable.Range(0, random.Next(most)).Select(_ => random.Next(60)).Distinct().Order().ToList();
        switch (random.Next(5))
        {
            // Offsets for each ending, as in Dark Souls II
            case 0:
                foreach (var id in Ids(6))
                {
                    files.Add(NewFile(random, id * 10 + 10, In("tex", $"s{id * 10:D6}.tpf")));
                    if (random.Next(2) == 0)
                        files.Add(NewFile(random, id * 10 + 250 + (random.Next(15) == 0 ? 1 : 0), In("tex", $"s{id * 10:D6}_n.tpf")));
                    if (random.Next(2) == 0)
                        files.Add(NewFile(random, id * 10 + 1250, In("model", $"s{id * 10:D6}.flv")));
                }
                files = files.OrderBy(f => f.ID).ToList();
                break;
            // By position
            case 1:
                var names = Ids(4).Select(id => In("effect", $"f{id:D7}.ffx")).Concat(Ids(5).Select(id => In("tex", $"s{id:D4}.tpf"))).Concat(Ids(4).Select(id => In("model", $"s{id:D4}.flver")));
                files.AddRange(names.ToList().Select((name, index) => NewFile(random, index, name)));
                break;
            // A range for each kind
            case 2:
            case 3:
                foreach (var (kind, folder, extension) in new[] { (0, "effect", ".fxr"), (1, "tex", ".tpf"), (2, "model", ".flver"), (3, "hkx", ".anibnd"), (4, "list", ".ffxreslist") })
                    if (random.Next(3) > 0)
                        files.AddRange(Ids(5).Select((id, index) => (id, index)).ToList().Select(x => NewFile(random, kind * 100000 + x.index, In(folder, $"{(kind is 0 or 4 ? "f" : "s")}{x.id:D5}{(kind == 1 ? "_a" : "")}{extension}"))));
                break;
            default:
                files.AddRange(Enumerable.Range(0, random.Next(6)).Select(i => NewFile(random, random.Next(50) * (random.Next(4) == 0 ? 10000 : 1), In("any", $"{(random.Next(5) == 0 ? "x" : "s")}{random.Next(60):D6}{new[] { ".tpf", ".flv", ".TPF", ".anibnd", "" }[random.Next(5)]}"))));
                break;
        }
        return files;
    }

    // ---- What a user imports ----

    private static List<object> ImportCases()
    {
        var cases = new List<object>();
        var temp = Directory.CreateTempSubdirectory("VisualFxCoreImport").FullName;
        byte[] Flver(int version, bool isBig) => [.. "FLVER\0"u8, .. isBig ? "B\0"u8 : "L\0"u8, .. BitConverter.GetBytes(isBig ? BinaryPrimitives.ReverseEndianness(version) : version), .. new byte[200]];
        void Add(ProjectType game, string kind, string file, byte[] bytes, string[] samples, DCXType compression = DCXType.None)
        {
            var path = Path.Join(temp, file);
            File.WriteAllBytes(path, bytes);
            FxResourceSample sample = null;
            var contents = samples.Select(s => s switch { "flver0" => Flver(0x15, true), "flver2" => Flver(0x20014, false), "other" => [1, 2, 3], _ => Texture("sample", s) }).ToArray();
            if (contents.Length > 0)
            {
                sample = new FxResourceSample { Bytes = contents[0], Dcx = compression, FileId = 0 };
                if (kind == "texture")
                {
                    sample.Tpf = TPF.Read(contents[0]);
                    foreach (var tpf in contents.Select(c => TPF.Read(c)))
                        sample.Formats.TryAdd((int)new DDS(FxResourceFiles.ToDds(tpf, tpf.Textures[0])).GetDXGIFormat(), tpf.Textures[0].Format);
                }
            }
            var result = FxResourceImport.Build(kind, path, "s00077_a", sample, game, out var error);
            var type = DCXType.None;
            var plain = result == null ? null : DCX.Is(result) ? DCX.Decompress(result, out type).ToArray() : result;
            cases.Add(new
            {
                Game = game, Kind = kind, File = file, Bytes = Convert.ToBase64String(bytes), Samples = contents.Select(Convert.ToBase64String).ToArray(), SampleCompression = compression.ToString(),
                Result = plain == null ? null : Convert.ToBase64String(plain), Compression = type.ToString(), IsWrong = error != null
            });
        }

        Add(ProjectType.ER, "texture", "a.tpf", Texture("x", "bc7"), ["bc7", "dxt5"]);
        Add(ProjectType.ER, "texture", "a.TPF.dcx", DCX.Compress(Texture("x", "dxt5"), Dcx44).ToArray(), ["bc7", "dxt5"]);
        Add(ProjectType.ER, "texture", "a.png", Texture("x", "dxt5"), ["bc7", "dxt5"]);
        Add(ProjectType.ER, "texture", "a.dds", Dds("dxt5"), ["dxt5"]);
        Add(ProjectType.DS2, "texture", "a.dds", Dds("dxt1"), ["dxt1"]);
        Add(ProjectType.DS1, "texture", "a.dds", Dds("dxt5"), []);
        Add(ProjectType.DS3, "texture", "a.dds", Dds("rgba"), ["rgba"]);
        Add(ProjectType.DES, "texture", "a.dds", Dds("dxt1"), ["ps3", "ps3b"]);
        Add(ProjectType.DES, "texture", "a.tpf", Texture("x", "ps3b"), ["ps3", "ps3b"]);
        Add(ProjectType.BB, "texture", "a.dds", Dds("dxt1"), ["ps4"]);
        Add(ProjectType.ER, "texture", "a.tpf", new TPF { Platform = TPF.TPFPlatform.PC, Encoding = 1, Flag2 = 3 }.Write(), []);
        Add(ProjectType.ER, "texture", "a.dds", [1, 2, 3], []);
        foreach (var (game, own) in new[] { (ProjectType.DES, "flver0"), (ProjectType.ER, "flver2") })
        {
            Add(game, "model", "a.flver", Flver(0x15, true), [own]);
            Add(game, "model", "a.flv", Flver(0x20014, false), [own], Dcx44);
        }
        Add(ProjectType.ER, "model", "a.flver", Flver(0x20014, false), []);
        Add(ProjectType.ER, "model", "a.flver", Flver(0x20014, false), ["other"]);
        Add(ProjectType.ER, "model", "a.flver.dcx", DCX.Compress(Flver(0x2001A, false), Dcx44).ToArray(), ["flver2"]);
        Add(ProjectType.ER, "model", "a.flver", [1, 2, 3], ["flver2"]);
        var files = new List<BinderFile> { new(Binder.FileFlags.Flag1, 0, "a.hkx", new byte[] { 1, 2 }) };
        Add(ProjectType.ER, "anibnd", "a.anibnd", new BND4 { Files = files, Version = "1" }.Write(DCXType.None), ["other"], Dcx44);
        Add(ProjectType.DES, "anibnd", "a.anibnd.dcx", new BND3 { Files = files, Version = "1" }.Write(DCXType.DCX_EDGE), ["other"]);
        Add(ProjectType.DES, "anibnd", "a.anibnd", [1, 2, 3, 4, 5], []);
        Directory.Delete(temp, true);
        return cases;
    }
}
