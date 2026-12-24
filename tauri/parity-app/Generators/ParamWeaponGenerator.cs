using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using System.Collections;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.ParamWeaponGeneratorFixtures;

/// <summary>
/// The Weapon Generator: what it learns from made-up weapons and their infusions in five games, the rows it plans and
/// makes with that and with rules that fail, and its settings file.
/// </summary>
public sealed class ParamWeaponGenerator : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Instance;

    private sealed record Item(int Id, string Name, SortedDictionary<string, double> Fields);

    /// <summary>What an infusion does: its place, name and its changes to the fields of a weapon.</summary>
    private sealed record Infused(int Offset, string Name, Action<Func<string, double>, Action<string, double>, Random> Change, double Share = 0.9);

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(ParamWeaponGenerator).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Startup.Current ??= new Startup();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        CFG.Current ??= new CFG();

        var temp = Directory.CreateTempSubdirectory("ParamWeaponGenerator").FullName;
        try
        {
            var all = new { Games = Games(temp).ToArray(), Files = Files(temp).ToArray() };
            var json = JsonSerializer.SerializeToUtf8Bytes(all, new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
            using var packed = new MemoryStream();
            using (var gzip = new GZipStream(packed, CompressionLevel.SmallestSize, true))
                gzip.Write(json);
            fixtures.Bytes("weapon_generator.json.gz", packed.ToArray());
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    #region Weapons

    private static readonly string[] Kinds = ["Dagger", "Straight Sword", "Greataxe", "Spear", "Halberd", "Bow"];

    private static List<Item> Weapons(ProjectType game, int block, int levels, Func<string, string, string> infusedName, Infused[] infusions, PARAMDEF def)
    {
        var random = new Random((int)game * 7);
        var fields = def.Fields.Select(f => f.InternalName).ToHashSet();
        var items = new List<Item>();
        for (var weapon = 0; weapon < 36; weapon++)
        {
            var kind = weapon % Kinds.Length;
            // Now and then one without a name, or with spaces around it
            var name = weapon % 13 == 12 ? "" : weapon % 11 == 10 ? $" {Kinds[kind]} {weapon} " : $"{Kinds[kind]} {weapon}";
            var id = (weapon + 1) * block;
            var start = new SortedDictionary<string, double>(StringComparer.Ordinal);
            void Put(string field, double value)
            {
                if (fields.Contains(field))
                    start[field] = value;
            }
            Put("weight", Math.Round(1.5 + kind * 2.25, 2));
            Put("sellValue", 100 * (weapon + 1));
            Put("wepType", kind * 2 + 1);
            Put("weaponCategory", kind % 3);
            Put("wepmotionCategory", 20 + kind);
            Put("reinforceTypeId", kind == 5 ? 2200 : 0);
            Put("materialSetId", 0);
            Put("iconId", weapon + 10);
            Put("attackBasePhysics", 80 + random.Next(0, 60));
            Put("attackBaseStamina", 40 + kind * 5);
            Put("correctStrength", 10 + random.Next(0, 50));
            Put("correctAgility", 10 + random.Next(0, 50));
            Put("spEffectBehaviorId0", weapon % 4 == 0 ? 6000 + kind : -1);
            Put("residentSpEffectId", weapon % 3 == 0 ? -1 : 100);
            for (var level = 0; level <= levels; level++)
            {
                var row = new SortedDictionary<string, double>(start, StringComparer.Ordinal);
                if (level > 0 && row.ContainsKey("attackBasePhysics"))
                    row["attackBasePhysics"] += 7 * level;
                items.Add(new(id + level, level == 0 || name == "" ? name : $"{name}+{level}", row));
            }
            var own = items.TakeLast(levels + 1).ToArray();
            foreach (var infusion in infusions)
            {
                if (random.NextDouble() > infusion.Share)
                    continue;
                foreach (var item in own)
                {
                    var row = new SortedDictionary<string, double>(item.Fields, StringComparer.Ordinal);
                    infusion.Change(f => item.Fields.GetValueOrDefault(f), (f, v) => { if (fields.Contains(f)) row[f] = v; }, random);
                    items.Add(new(item.Id + infusion.Offset, item.Name == "" ? "" : infusedName(item.Name.Trim(), infusion.Name), row));
                }
            }
        }
        // Rows that are no weapons, one ID twice, and not in order
        items.Add(new(block * 40 + 7, "Something else", new()));
        items.Add(new(block, "A second one", new()));
        return [.. items.OrderBy(i => i.Id).ThenBy(i => i.Name, StringComparer.Ordinal).Append(new(block * 38, "Last", new()))];
    }

    private static readonly Infused[] ManyInfusions =
    [
        new(100, "Heavy", (get, set, random) =>
        {
            set("reinforceTypeId", get("reinforceTypeId") + 100);
            set("correctStrength", Math.Round(get("correctStrength") * 1.8));
            set("correctAgility", 0);
            set("materialSetId", 3);
        }),
        new(200, "Keen", (get, set, random) =>
        {
            set("reinforceTypeId", get("reinforceTypeId") + 200);
            // Now and then not a whole number
            set("correctAgility", random.Next(20) == 0 ? 21.6 : Math.Round(get("correctAgility") * 1.6 + random.Next(0, 2)));
            set("correctStrength", Math.Floor(get("correctStrength") * 0.55));
            set("materialSetId", 3);
        }),
        new(300, "Fire", (get, set, random) =>
        {
            set("reinforceTypeId", get("reinforceTypeId") + 300);
            set("attackBasePhysics", Math.Round(get("attackBasePhysics") * 0.75));
            set("attackBaseFire", Math.Round(get("attackBasePhysics") * 0.75));
            set("iconId", get("iconId") + 1000);
            set("weight", get("weight") + 0.35);
            set("materialSetId", 4);
        }),
        new(400, "Magic", (get, set, random) =>
        {
            set("reinforceTypeId", get("reinforceTypeId") + 400);
            set("attackBasePhysics", Math.Round(get("attackBasePhysics") * (0.5 + get("wepType") / 40)));
            set("attackBaseMagic", 60 + 10 * get("weaponCategory"));
            set("correctMagic", Math.Round((get("correctStrength") + get("correctAgility")) * 0.8));
            set("weight", get("weight") * 1.31);
        }),
        new(900, "Poison", (get, set, random) =>
        {
            set("reinforceTypeId", get("reinforceTypeId") + 900);
            // By kind, and what refers to nothing stays so
            set("spEffectBehaviorId0", 7000 + 10 * get("wepmotionCategory"));
            set("residentSpEffectId", get("residentSpEffectId") == -1 ? -1 : get("residentSpEffectId") + 5);
            set("sellValue", random.Next(1, 100000));
        }),
        // Too few to be one
        new(500, "Pot", (get, set, random) => set("materialSetId", 9), 0.1),
    ];

    #endregion

    private static IEnumerable<object> Games(string temp)
    {
        var far = ManyInfusions.Append(new(1100, "Blood", (get, set, random) =>
        {
            set("reinforceTypeId", get("reinforceTypeId") + 1100);
            set("spEffectBehaviorId0", 8000 + get("weaponCategory"));
            set("correctStrength", Math.Round(get("correctStrength") * 0.9));
        })).ToArray();
        var few = ManyInfusions.Take(3).ToArray();
        yield return Game(temp, ProjectType.DS1R, 1000, 5, (name, infusion) => $"{infusion} {name}", ManyInfusions);
        yield return Game(temp, ProjectType.ER, 10000, 0, (name, infusion) => $"{infusion} {name}", far);
        yield return Game(temp, ProjectType.DS3, 10000, 0, (name, infusion) => $"{name} [{infusion}]", far);
        yield return Game(temp, ProjectType.DES, 1000, 0, (name, infusion) => infusion == "Keen" ? "Unlike" : $"{name} ({infusion})", few);
        yield return Game(temp, ProjectType.BB, 10000, 2, (_, _) => "Nameless", few);
    }

    private static object Game(string temp, ProjectType game, int block, int levels, Func<string, string, string> infusedName, Infused[] infusions)
    {
        var def = PARAMDEF.XmlDeserialize(Path.Join(Environment.CurrentDirectory, "Assets", "PARAM", game.ToString(), "Defs", "EquipParamWeapon.xml"), true);
        var param = new Param(def, false, 0);
        var items = Weapons(game, block, levels, infusedName, infusions, def);
        foreach (var item in items)
        {
            var row = new Param.Row(item.Id, item.Name == "" ? null : item.Name, param);
            param.AddRow(row);
            foreach (var (field, value) in item.Fields)
            {
                var column = param[field];
                column.SetValue(row, Convert.ChangeType(value, column.GetValue(row).GetType()));
            }
        }
        // Some rows have a title, by another pattern
        var titles = items.Where(i => i.Id % 7 != 0 && i.Name != "").DistinctBy(i => i.Id).ToDictionary(i => i.Id, i =>
        {
            var infusion = infusions.FirstOrDefault(f => f.Offset == i.Id % block / 100 * 100 && i.Id % block >= 100);
            var weapon = (items.FirstOrDefault(o => o.Id == i.Id / block * block) ?? i).Name.Trim();
            return infusion == null ? weapon : $"{infusion.Name}: {weapon}";
        });

        var plain = new WeaponGeneratorStore();
        var stores = new (string Name, bool HasTitles, WeaponGeneratorStore Store)[]
        {
            ("plain", false, plain),
            ("titles", true, new()),
            ("stats", true, new() { LearnStatRules = true }),
            ("other fields", false, new() { LearnStatRules = true, IdBlock = 1000, StatFields = " correct*th ,attackBase*, *ce*l*e, !, !*Stamina,x", GroupFields = "nothing, weaponCategory,, weight" }),
            ("no fields", false, new() { LearnStatRules = true, StatFields = "", GroupFields = "", IdBlock = 0 }),
        };
        var learned = new List<object>();
        foreach (var (name, hasTitles, store) in stores)
        {
            var before = JsonSerializer.Serialize(store, WeaponGeneratorSerializationContext.Default.WeaponGeneratorStore);
            var stats = new WeaponGeneratorStatOptions { LearnStats = store.LearnStatRules, StatFields = store.StatFields, GroupFields = store.GroupFields };
            var result = WeaponGeneratorCore.Learn(param, store.IdBlock, hasTitles ? id => titles.GetValueOrDefault(id) : null, stats);
            store.IdBlock = result.IdBlock;
            store.Infusions = result.Infusions;
            learned.Add(new
            {
                Name = name,
                HasTitles = hasTitles,
                Before = before,
                After = JsonSerializer.Serialize(store, WeaponGeneratorSerializationContext.Default.WeaponGeneratorStore),
                Bases = result.BaseCount,
                Ignored = result.IgnoredOffsets,
                Stats = WeaponGeneratorCore.MatchStatFields(param, store.StatFields).Select(s => $"{s.Column.Def.InternalName} {s.Family}"),
            });
        }

        var made = new List<object>
        {
            Make(temp, param, stores[2].Store, [0, 1, 2, 3, 40, 41, items.Count - 1]),
            Make(temp, param, ByHand(stores[0].Store.IdBlock), Enumerable.Range(0, items.Count).Reverse().Where(i => items[i].Id < block * 9)),
        };
        return new { Game = game.ToString(), Rows = items, Titles = titles, Learned = learned, Made = made };
    }

    /// <summary>Rules of every kind, and those that can't be applied.</summary>
    private static WeaponGeneratorStore ByHand(int block)
    {
        static WeaponGeneratorRule Rule(string field, WeaponGeneratorRuleOp op, string value, string sources = "", string group = "", bool round = false, params (string, string)[] groups) => new()
        {
            Field = field,
            Op = op,
            Value = value,
            SourceFields = sources,
            GroupField = group,
            Round = round,
            Groups = [.. groups.Select(g => new WeaponGeneratorRuleGroup { Key = g.Item1, Value = g.Item2 })],
        };
        return new()
        {
            IdBlock = block,
            ExistingMode = WeaponGeneratorExistingMode.Overwrite,
            Infusions =
            [
                new()
                {
                    Name = "Odd {name}",
                    IdOffset = 700,
                    RowNameTemplate = "<{infusion}|{name}|{infusion}>",
                    Rules =
                    [
                        Rule(" weight ", WeaponGeneratorRuleOp.Multiply, " 1.5e0 "),
                        Rule("attackBasePhysics", WeaponGeneratorRuleOp.Multiply, "0.5"),
                        Rule("attackBaseFire", WeaponGeneratorRuleOp.ScaleFrom, "0.25", "attackBasePhysics + attackBaseStamina +"),
                        Rule("attackBaseMagic", WeaponGeneratorRuleOp.Set, "70000"),
                        Rule("correctStrength", WeaponGeneratorRuleOp.Multiply, "0.33", round: true),
                        Rule("correctAgility", WeaponGeneratorRuleOp.ScaleFrom, "0.33", "correctStrength", "weaponCategory", false, ("0", "1.25"), (" 1 ", "-1")),
                        Rule("spEffectBehaviorId0", WeaponGeneratorRuleOp.Add, "10"),
                        Rule("materialSetId", WeaponGeneratorRuleOp.Set, "2.5", group: "weight", groups: [("1.5", "7"), ("3.75", "-0.5")]),
                        Rule("", WeaponGeneratorRuleOp.Set, "x"),
                        Rule("nothing", WeaponGeneratorRuleOp.Set, "1"),
                        Rule("sellValue", WeaponGeneratorRuleOp.Set, "1,000"),
                        Rule("sellValue", WeaponGeneratorRuleOp.Set, "1e10"),
                        Rule("iconId", WeaponGeneratorRuleOp.ScaleFrom, "1"),
                        Rule("iconId", WeaponGeneratorRuleOp.ScaleFrom, "1", "iconId+weight+nothing"),
                        Rule("iconId", WeaponGeneratorRuleOp.Add, "-11"),
                    ],
                },
                new() { Name = null, IdOffset = 100, RowNameTemplate = "", Rules = [] },
                new() { Name = "Twice", IdOffset = 100 },
                new() { Name = "Off", IdOffset = 300, Enabled = false },
                new() { Name = "Below", IdOffset = -block - 1 },
                new() { Name = "Next", IdOffset = 1, Rules = [Rule("weight", WeaponGeneratorRuleOp.Set, "1e40"), Rule("weight", WeaponGeneratorRuleOp.Set, "0.1"), new() { Field = "weight", Value = "9", Enabled = false }] },
            ],
        };
    }

    private static object Make(string temp, Param param, WeaponGeneratorStore store, IEnumerable<int> selected)
    {
        var generator = new StudioCore.Editors.ParamEditor.ParamWeaponGenerator(null, Project(Path.Join(temp, "none"))) { Store = store };
        var chosen = selected.Distinct().Select(i => param.Rows[i]).ToList();
        // As GetSelectedRows gives them
        var build = generator.GetType().GetMethod("BuildPlan", Hidden);
        var plan = build.Invoke(generator, [param, chosen.OrderBy(r => r.ID).ToList()]);
        T Get<T>(object from, string name) => (T)from.GetType().GetField(name, Hidden).GetValue(from);

        var rows = new List<object>();
        foreach (var item in Get<IEnumerable>(plan, "Items"))
        {
            var (source, infusion) = (Get<Param.Row>(item, "Source"), Get<WeaponGeneratorInfusion>(item, "Infusion"));
            var row = new Param.Row(source) { ID = Get<int>(item, "TargetId") };
            row.Name = WeaponGeneratorCore.FormatName(infusion.RowNameTemplate, source.Name, infusion.Name);
            var errors = WeaponGeneratorCore.ApplyRules(row, source, infusion);
            static string Text(object value) => Convert.ToString(value, System.Globalization.CultureInfo.InvariantCulture);
            rows.Add(new
            {
                Source = IndexOf(param, source),
                Infusion = store.Infusions.IndexOf(infusion),
                Id = row.ID,
                Exists = Get<bool>(item, "Exists"),
                row.Name,
                Changed = param.Columns.Where(c => c.GetValue(row) is not byte[] && !c.GetValue(row).Equals(c.GetValue(source)))
                    .ToDictionary(c => c.Def.InternalName, c => Text(c.GetValue(row))),
                Errors = errors,
            });
        }
        return new
        {
            Store = JsonSerializer.Serialize(store, WeaponGeneratorSerializationContext.Default.WeaponGeneratorStore),
            Selected = chosen.Select(r => IndexOf(param, r)),
            Bases = Get<int>(plan, "BaseCount"),
            Ignored = Get<int>(plan, "IgnoredSelected"),
            Rows = rows,
        };
    }

    private static int IndexOf(Param param, Param.Row row) => param.IndexOfRow(row);

    private static ProjectEntry Project(string path)
    {
        var project = (ProjectEntry)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEntry));
        var descriptor = (ProjectDescriptor)RuntimeHelpers.GetUninitializedObject(typeof(ProjectDescriptor));
        descriptor.ProjectPath = path;
        project.Descriptor = descriptor;
        return project;
    }

    /// <summary>Settings as C# reads them and writes them again.</summary>
    private static IEnumerable<object> Files(string temp)
    {
        var files = new (string Name, string Text)[]
        {
            ("empty", "{}"),
            ("old", """{ "ParamName": "EquipParamCustomWeapon", "IdBlock": 1000, "StatFields": null, "GroupFields": null, "Infusions": [ { "Name": "Heavy", "Rules": null }, { "Name": "Käse <b>'\"&", "IdOffset": -5, "Rules": [ { "Field": "weight", "Op": "scalefrom", "Groups": null, "Accuracy": 0.123456789012345 }, { "Op": 2, "Accuracy": 1, "Round": true, "Groups": [ { "Key": "1" }, {} ] } ] } ] }"""),
            ("all", """{ "ExistingMode": "Overwrite", "IncludeUpgradeRows": false, "GenerateFmg": false, "CopyOtherTextSlots": false, "OverwriteFmg": true, "LearnStatRules": true, "StatFields": "", "GroupFields": "a,b", "Infusions": null }"""),
        };
        foreach (var (name, text) in files)
        {
            var folder = Path.Join(temp, name);
            var path = Path.Join(folder, ".smithbox", "Workflow", "Weapon Generator", "Weapon Generator.json");
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllText(path, text, new UTF8Encoding(false));
            var generator = new StudioCore.Editors.ParamEditor.ParamWeaponGenerator(null, Project(folder));
            generator.GetType().GetMethod("Save", Hidden).Invoke(generator, null);
            yield return new { Name = name, Text = text, Written = File.ReadAllText(path) };
        }
    }
}
