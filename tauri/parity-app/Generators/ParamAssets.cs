using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using System.Reflection;
using System.Text;
using System.Text.Json;

namespace Smithbox.Parity.ParamAssetsFixtures;

/// <summary>
/// What the Param Editor reads from Assets/PARAM, for every game, and how the files of a project change it. The shipped
/// files are too large to repeat, so there is a hash of each META file and list.
/// </summary>
public sealed class ParamAssets : IFixtureGenerator
{
    public string Crate => "ed-param";

    private static readonly ProjectType[] Games =
    [
        ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.DS2, ProjectType.DS2S, ProjectType.BB, ProjectType.DS3,
        ProjectType.SDT, ProjectType.ER, ProjectType.AC6, ProjectType.NR, ProjectType.DB_NT, ProjectType.DB
    ];

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(ParamAssets).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The paramdefs are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        var temp = Directory.CreateTempSubdirectory("ParamAssets").FullName;
        try
        {
            fixtures.Json("param_assets/games.json", Games.ToDictionary(g => g.ToString(), g => Shipped(g, temp)));
            fixtures.Json("param_assets/meta_cases.json", MetaCases(temp));
            fixtures.Json("param_assets/project.json", OfProject(temp));
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static ParamData Open(ProjectType game, string project) => new(new ProjectEntry
    {
        Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = project, DataPath = project }
    });

    private static object Shipped(ProjectType game, string temp)
    {
        var data = Open(game, temp);
        data.SetupParamDefs().Wait();
        var metas = new SortedDictionary<string, string>(StringComparer.Ordinal);
        // The first file of a type counts, and the names differ in case, so this does what Windows does
        var assets = Path.Join("Assets", "PARAM", game.ToString());
        var metaFiles = Directory.Exists(Path.Join(assets, "Param Meta")) ? Directory.GetFiles(Path.Join(assets, "Param Meta")) : [];
        foreach (var file in Directory.GetFiles(Path.Join(assets, "Defs"), "*.xml").OrderBy(f => f.ToUpperInvariant(), StringComparer.Ordinal))
        {
            var def = PARAMDEF.XmlDeserialize(file, true);
            if (metas.ContainsKey(def.ParamType))
                continue;
            var meta = new ParamMeta(data);
            var name = Path.GetFileName(file);
            meta.XmlDeserialize(metaFiles.FirstOrDefault(f => Path.GetFileName(f).Equals(name, StringComparison.OrdinalIgnoreCase), name), def);
            metas.Add(def.ParamType, Hash(Meta(meta, def)));
        }
        return new { Metas = metas, Lists = Lists(data) };
    }

    /// <summary>A hash of each list. Sorted, because the C# has them in the order of the disk.</summary>
    private static Dictionary<string, string> Lists(ParamData data)
    {
        Task[] tasks =
        [
            data.SetupParamAnnotations(), data.SetupParamEnums(), data.SetupSecondaryLanguageOptions(), data.SetupGraphAnnotations(),
            data.SetupRowFmgAnnotations(), data.SetupIconConfigurations(), data.SetupTableParamList(), data.SetupTableGroupNames(),
            data.SetupParamReloaderOffsets(), data.SetupParamCategories(), data.SetupParamCommutativityGroups(),
            data.SetupFieldReferenceGroups(), data.SetupFieldLayouts()
        ];
        Task.WaitAll(tasks);
        static IEnumerable<T> By<T>(IEnumerable<T> items, Func<T, string> key) => items.OrderBy(key, StringComparer.Ordinal);
        return new Dictionary<string, string>
        {
            ["typeInfo"] = Hash(new { data.ParamTypeInfo.Mapping, data.ParamTypeInfo.Exceptions }),
            ["annotations"] = Hash(data.ParamAnnotations.Entries.ToDictionary(e => e.Key.Name, e => e.Value.Params.DistinctBy(p => p.Type).ToDictionary(
                p => p.Type, p => new { p.Param, p.Name, p.Description, Fields = p.Fields.DistinctBy(f => f.Field) }))),
            ["enums"] = Hash(By(data.Enums.List, e => e.Key)),
            ["rowNameLanguages"] = Hash(data.RowImportLanguages.Options),
            ["annotationLanguages"] = Hash(data.ParamAnnotationLanguages.Languages),
            ["graphs"] = Hash(data.GraphAnnotations.Groups),
            ["rowFmgs"] = Hash(data.RowFmgAnnotations.Entries),
            ["icons"] = Hash(By(data.IconConfigurations.Groups, e => e.Name)),
            ["tableParams"] = Hash(data.TableParamList.Params),
            ["tableNames"] = Hash(By(data.TableGroupNames.Groups, e => e.Param)),
            ["reloader"] = Hash(By(data.ParamReloaderOffsets.Groups, e => e.exeVersion)),
            ["categories"] = Hash(By(data.ParamCategories.Categories, e => e.Key)),
            ["commutativity"] = Hash(By(data.ParamCommutativityGroups.Groups, e => e.Name)),
            ["fieldReferences"] = Hash(By(data.FieldReferenceGroups.Entries, e => e.Name)),
            ["layouts"] = Hash(By(data.FieldLayouts.Entries, e => e.Name))
        };
    }

    private static object OfProject(string temp)
    {
        const string assets = ".smithbox/Assets/PARAM/NR";
        var names = "[{\"Language\":\"English\",\"Text\":\"From the project\"}]";
        var files = new Dictionary<string, string>
        {
            [$"{assets}/Param Enums/first.json"] = $$"""{"Key":"ATKPARAM_ATKATTR_TYPE","Names":{{names}},"Options":[{"Key":"1","Names":{{names}},"Descriptions":null}]}""",
            [$"{assets}/Param Enums/new.json"] = $$"""{"Key":"NEW","Key":"NEWER","Unknown":[1],"Names":null,"Options":[{"Key":"1","Names":[{"Language":"Japanese","Text":"\u6B66\u5668"}]}]}""",
            [$"{assets}/Param Enums/damaged.json"] = "{\"Key\":\"DAMAGED\",",
            [$"{assets}/Param Categories/new.json"] = """{"Key":"NEW","ForceTop":true,"DisplayNames":[{"Language":"English","Name":"New"}],"Params":["Bullet"]}""",
            [$"{assets}/Param Commutativity Groups/new.json"] = """{"Name":"New","Params":["Bullet","Magic"]}""",
            [$"{assets}/Field Layouts/new.json"] = """{"Name":"New","Groups":[{"Key":"a","Names":[],"Fields":["x"],"ChanceLot":{"TargetField":"x","ChanceSet":["x","y"]}}],"TotalChanceLot":null}""",
            [$"{assets}/Field Reference Groups/new.json"] = """{"Name":"New","Instances":[{"Param":"Bullet","DisplayName":"B"}]}""",
            [$"{assets}/Icon Configurations/new.json"] = """{"Name":"New","File":"f","SubTexturePrefix":"p","InternalFiles":["a"],"RestrictToInternalFiles":false}""",
            [$"{assets}/Graph Annotations/Annotations.json"] = """{"Groups":[{"Param":"CalcCorrectGraph","RowID":"0","X":"project","Y":"y"}]}""",
            [$"{assets}/Row FMG Annotations/Annotations.json"] = """{"Entries":[{"Param":"New","FmgName_Base":"b","FmgName_DLC1":null}]}""",
            [".smithbox/Project/Table Params.json"] = """{"Params":["ItemTableParam","New"]}""",
            [".smithbox/Project/Param Table Names/English/ItemTableParam.json"] = """{"Param":"ItemTableParam","Entries":[{"ID":0,"Name":"project"},{"ID":-7,"Name":"new"},{"ID":-7,"Name":"again"}]}""",
            [".smithbox/Project/Param Table Names/English/New.json"] = """{"Param":"New","Entries":[{"ID":1,"Name":"one"}]}"""
        };
        var project = Path.Join(temp, "project");
        foreach (var (path, text) in files)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(project, path)));
            File.WriteAllText(Path.Join(project, path), text);
        }

        var results = new List<object>();
        foreach (var addition in new[] { false, true })
        {
            foreach (var replace in new[] { false, true })
            {
                foreach (var field in typeof(ParamEditorSettings).GetFields().Where(f => f.Name.StartsWith("Param_Editor_Enable_")))
                    field.SetValue(CFG.Current.ParamEditor, field.Name.EndsWith("Addition") ? addition : replace);
                var data = Open(ProjectType.NR, project);
                data.SetupParamDefs().Wait();
                results.Add(new { Addition = addition, Override = replace, Lists = Lists(data) });
            }
        }
        CFG.Current = new CFG();
        return new { Files = files, Results = results };
    }

    private const string Def = """
        <?xml version="1.0" encoding="utf-8"?>
        <PARAMDEF XmlVersion="3"><ParamType>TEST</ParamType><DataVersion>1</DataVersion><BigEndian>False</BigEndian><Unicode>True</Unicode>
        <FormatVersion>203</FormatVersion><Fields><Field Def="s32 a" /><Field Def="s32 b" RemovedVersion="2" /><Field Def="s32 b" FirstVersion="2" />
        <Field Def="u8 c_値:1" /><Field Def="u8 c:1" /><Field Def="u8 値:1" /><Field Def="u8 0x1:1" /></Fields></PARAMDEF>
        """;

    private static object MetaCases(string temp)
    {
        string[] attributes =
        [
            "Refs=\"NpcParam,Bullet(kind=1),ItemLot+100, Spaced + 5 ( kind = -2 ) \"", "Refs=\"\"", "Refs=\"A,,B\"", "Refs=\"A(kind)\"", "Refs=\"A(kind=x)\"", "Refs=\"A(kind=1\"",
            "Refs=\"A+x\"", "Refs=\"A+1+2\"", "Refs=\"A(b=1=2)\"", "Refs=\"A,\n    B,\r\n\tC&#10;,D &amp; E\"", "FmgRef=\"Title,Text+1(kind=3)\" FmgRefRoleOverride=\"r\"", "FmgRef=\"\"",
            "MapFmgRef=\"\"", "ExtRefs=\"name,a/b,c\n;second\"", "ExtRefs=\"\"", "Enum=\"E\"", "Enum=\"E\" ProjectEnum=\"P\"", "IsBool=\"\" Padding=\"0\" Obsolete=\"\" Separator=\"\" IsInvertedPercentage=\"\"",
            "ParticleAlias=\"\" SoundAlias=\"\" CutsceneAlias=\"\" CharacterAlias=\"\"", "FlagAlias=\"\" MovieAlias=\"\"", "FlagAlias=\"a=1=2\" MovieAlias=\" b = 2\"", "FlagAlias=\"a\" IsBool=\"\"",
            "TileRef=\"t\" VRef=\"v\" IconConfig=\"i\" DefaultValue=\"\n1\" ParamFieldOffset=\"3\" RefGroup=\"g\"", "DeepCopyTarget=\"\"", "DeepCopyTarget=\"Attack, Bullet\""
        ];
        string[] selfs =
        [
            "Wiki=\"a\r\nb\tc\" Notice=\"N\" FieldLayout=\"L\"", "BlockSize=\" 100 \" BlockStart=\"-1\" ConsecutiveIDs=\"\" OffsetSize=\"10\" FixedOffset=\"+5\" Row0Dummy=\"false\"", "BlockSize=\"x\"", "BlockSize=\"\"",
            "AlternativeOrder=\"\na,\nb , -,,c,\n\"", "AlternativeOrder=\"\"", "CalcCorrectDef=\"a,b,c,d,e,f,g,h,i,j,k\"", "CalcCorrectDef=\"a,b,c,d,e,f,g,h,i,j,k,l,m,n\"", "CalcCorrectDef=\"a,b\"",
            "SoulCostDef=\"a,b,c,d,1,713\"", "SoulCostDef=\"a,b,c,d,1\""
        ];
        var texts = attributes.Select(a => $"<PARAMMETA XmlVersion=\"0\"><Field><a {a} /></Field></PARAMMETA>")
            .Concat(selfs.Select(s => $"<PARAMMETA XmlVersion=\"0\"><Self {s} /><Field /></PARAMMETA>"))
            .Concat([
                "<PARAMMETA XmlVersion=\"1\" />", "<PARAMMETA />", "<OTHER XmlVersion=\"0\" />", "", "<PARAMMETA XmlVersion=\"0\">", "<PARAMMETA XmlVersion=\" 0\"/>",
                "<PARAMMETA XmlVersion=\"0\"><Field><b Enum=\"1\"/><c_ Enum=\"2\"/><c Enum=\"3\"/><b Enum=\"4\"/><_0x1 Enum=\"5\"/><b Enum=\"6\"/></Field></PARAMMETA>",
                "<PARAMMETA XmlVersion=\"0\"><Field><b Refs=\"A+x\"/></Field><Self Wiki=\"1\"/><Self Wiki=\"2\"/><Field><b Enum=\"4\"/></Field></PARAMMETA>",
                "<PARAMMETA XmlVersion=\"0\"><ColorEdit><ColorEditor Name=\"n\" Fields=\"r,g,b\" PlacedField=\"a\"/><Other/></ColorEdit><DisplayNames><NameEntry Param=\"P\" Name=\"N\"/></DisplayNames><!-- c --></PARAMMETA>"
            ]);
        var file = Path.Join(temp, "meta.xml");
        File.WriteAllText(file, Def);
        var def = PARAMDEF.XmlDeserialize(file, true);
        return new
        {
            Def,
            Cases = texts.Select(text =>
            {
                File.WriteAllText(file, text);
                try
                {
                    var meta = new ParamMeta();
                    meta.XmlDeserialize(file, def);
                    return new { Text = text, Meta = Meta(meta, def) };
                }
                catch (Exception)
                {
                    return new { Text = text, Meta = (object)null };
                }
            }).ToArray()
        };
    }

    /// <summary>With the names and the shape of the Rust types.</summary>
    private static object Meta(ParamMeta meta, PARAMDEF def)
    {
        static object Condition(string field, int value) => field == null ? null : new { field, value };
        static object Alias(bool show, string field, string value) => !show ? null : new { condition = string.IsNullOrEmpty(field) && string.IsNullOrEmpty(value) ? null : new { field, value }, show };
        return new
        {
            wiki = meta.Wiki,
            notice = meta.Notice,
            fieldLayout = meta.FieldLayout,
            blockSize = meta.BlockSize,
            blockStart = meta.BlockStart,
            consecutiveIds = meta.ConsecutiveIDs,
            offsetSize = meta.OffsetSize,
            fixedOffset = meta.FixedOffset,
            row0Dummy = meta.Row0Dummy,
            alternateOrder = meta.AlternateOrder,
            calcCorrect = meta.CalcCorrectDef is not { } curve ? null : new { stageMaxVal = curve.stageMaxVal, stageMaxGrowVal = curve.stageMaxGrowVal, adjPointMaxGrowVal = curve.adjPoint_maxGrowVal, fcsMaxDist = curve.fcsMaxdist },
            soulCost = meta.SoulCostDef is not { } cost ? null : new
            {
                initInclinationSoul = cost.init_inclination_soul,
                adjustmentValue = cost.adjustment_value,
                boundaryInclinationSoul = cost.boundry_inclination_soul,
                boundaryValue = cost.boundry_value,
                costRow = cost.cost_row,
                maxLevel = cost.max_level_for_game
            },
            colorEditors = meta.ColorEditors.Select(e => new { name = e.Name, fields = e.Fields, placedField = e.PlacedField }).ToArray(),
            displayNames = meta.DisplayNames.Select(e => new { param = e.Param, name = e.Name }).ToArray(),
            fields = def.Fields.Select(f => meta.Fields[f]).Select(f => new
            {
                defaultValue = f.DefaultValue,
                refs = f.RefTypes?.Where(r => r.ParamName != null).Select(r => new { param = r.ParamName, offset = r.Offset, condition = Condition(r.ConditionField, r.ConditionValue) }).ToArray(),
                virtualRef = f.VirtualRef,
                fmgRefs = f.FmgRef?.Select(r => new { fmg = r.fmg, r.offset, condition = Condition(r.conditionField, r.conditionValue) }).ToArray(),
                fmgRefRole = f.FmgRefRoleOverride,
                mapFmgRefs = f.MapFmgRef?.Select(r => r.fmg).ToArray(),
                extRefs = f.ExtRefs?.Select(r => new { r.name, r.paths }).ToArray(),
                refGroup = f.RefGroup,
                tileRef = f.TileRef,
                iconConfig = f.IconConfig?.TargetConfiguration,
                enumName = f.ProjectEnumType,
                isBool = f.IsBool,
                isPadding = f.IsPaddingField,
                isObsolete = f.IsObsoleteField,
                isInvertedPercentage = f.IsInvertedPercentage,
                hasSeparator = f.AddSeparatorNextLine,
                particleAlias = f.ShowParticleEnumList,
                soundAlias = f.ShowSoundEnumList,
                cutsceneAlias = f.ShowCutsceneEnumList,
                characterAlias = f.ShowCharacterEnumList,
                flagAlias = Alias(f.ShowFlagEnumList, f.FlagAliasEnum_ConditionalField, f.FlagAliasEnum_ConditionalValue),
                movieAlias = Alias(f.ShowMovieEnumList, f.MovieAliasEnum_ConditionalField, f.MovieAliasEnum_ConditionalValue),
                paramFieldOffset = f.ParamFieldOffsetIndex,
                deepCopyTargets = f.DeepCopyTargetType
            }).ToArray()
        };
    }

    /// <summary>FNV-1a of the value, without members that are null, empty, false or zero, sorted by name.</summary>
    private static string Hash(object value)
    {
        var text = new StringBuilder();
        Append(text, JsonSerializer.SerializeToElement(value, new JsonSerializerOptions { IncludeFields = true }));
        var hash = 0xcbf29ce484222325UL;
        foreach (var b in Encoding.UTF8.GetBytes(text.ToString()))
            hash = (hash ^ b) * 0x100000001b3UL;
        return hash.ToString("x16");
    }

    private static void Append(StringBuilder text, JsonElement value)
    {
        switch (value.ValueKind)
        {
            case JsonValueKind.Object:
                text.Append('{');
                foreach (var member in value.EnumerateObject().OrderBy(m => m.Name, StringComparer.Ordinal))
                {
                    var start = text.Length;
                    text.Append(member.Name).Append(':');
                    var before = text.Length;
                    Append(text, member.Value);
                    if (text.ToString(before, text.Length - before) is "" or "[]" or "{}" or "0" or "false")
                        text.Length = start;
                    else
                        text.Append('\n');
                }
                text.Append('}');
                break;
            case JsonValueKind.Array:
                text.Append('[');
                foreach (var item in value.EnumerateArray())
                {
                    Append(text, item);
                    text.Append(',');
                }
                text.Append(']');
                break;
            case JsonValueKind.String:
                text.Append(value.GetString());
                break;
            case JsonValueKind.Null:
                break;
            case JsonValueKind.True:
                text.Append("true");
                break;
            case JsonValueKind.False:
                text.Append("false");
                break;
            default:
                text.Append(value.GetRawText());
                break;
        }
    }
}
