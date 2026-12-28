using System.Numerics;
using Param = Andre.Formats.Param;
using Havok;
using Havok.Files;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Utilities;

namespace Smithbox.Parity;

/// <summary>Character-scale math and the complete field lists, against the linked editor.</summary>
public sealed class VisualCharacterScale : IFixtureGenerator
{
    public string Crate => "ed-model";

    public void Generate(Fixtures fixtures)
    {
        const string folder = "character-scale/";
        static string[] Rules(IEnumerable<HavokScaleRule> rules) => rules.Select(r =>
            $"{r.ClassName} {r.Path} {r.Op} {r.Power}").ToArray();
        fixtures.Json(folder + "rules.json", new
        {
            Physics = Rules(CharacterScale.PhysicsRules(true)),
            FixedMass = Rules(CharacterScale.PhysicsRules(false)),
            Cloth = Rules(CharacterScale.ClothRules),
            Behavior = Rules(CharacterScale.BehaviorRules),
            Skeleton = Rules(CharacterScale.SkeletonRules),
            Clip = Rules(CharacterScale.ClipRules),
        });

        foreach (var (game, profile) in new[]
        {
            ("er", HavokProfile.ER), ("ac6", HavokProfile.AC6), ("bb", HavokProfile.BB),
            ("sdt", HavokProfile.SDT), ("ds3", HavokProfile.DS3)
        })
        {
            foreach (var kind in new[] { "_spline", "_interleaved" })
            {
                var file = game + kind + ".hkx";
                var path = Path.Join(fixtures.Directory, "..", "..", "..", "sb-resources", "tests", "fixtures",
                    "animation_data", "clips", file + ".dcx");
                var data = File.ReadAllBytes(path);
                var doc = HavokFile.Read(DCX.Is(data) ? DCX.Decompress(data).ToArray() : data, profile);
                if (CharacterScale.TryScaleClipExact(doc, 1.75f))
                    fixtures.Bytes(folder + file, HavokFile.Write(doc));
            }
            foreach (var file in new[] { game + "_convex", game + "_new" })
            {
                var path = Path.Join(fixtures.Directory, "..", "..", "..", "sb-collision", "tests", "fixtures", "shapes", file + ".hkx");
                var doc = HavokFile.Read(File.ReadAllBytes(path), profile);
                var rules = CharacterScale.PhysicsRules(file.EndsWith("_convex"));
                HavokFieldScale.Apply(doc, rules, 1.75f);
                fixtures.Bytes(folder + file + ".hkx", HavokFile.Write(doc));
            }
        }
        foreach (var name in new[] { "er", "ds3" })
        {
            var bytes = File.ReadAllBytes(Path.Join(fixtures.Directory, "..", "..", "..", "ed-maptools", "tests", "fixtures", "port", name + ".flver"));
            var flver = FLVER2.Read(bytes);
            CharacterScale.ScaleFlver(flver, 1.75f);
            fixtures.Bytes(folder + name + ".flver", flver.Write());
        }
        var ids = new[] { 0, 100, 11000, 150000, 123400, 1234100, 12340000, 12345678, 123456789, 1234000000, 1234567890, int.MaxValue };
        fixtures.Json(folder + "rows.json", ids.Select(id => new { Id = id, Moved = CharacterParamScale.MoveRowId(id, 1234, 5678) }));
        foreach (var game in new[] { ProjectType.DS3, ProjectType.BB, ProjectType.SDT, ProjectType.ER, ProjectType.AC6, ProjectType.NR })
        {
            var xml = Path.Join(fixtures.Directory, "..", "..", "..", "..", "..", "src", "Smithbox.Data", "Assets", "TAE", game.ToString(), "Defs", "Character.xml");
            fixtures.Json(folder + game + "-distances.json", CharacterScale.TimeActDistanceOffsets(game, xml));
        }
        LinkedRows(fixtures, folder);
        var matrix = new Matrix4x4(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
        fixtures.Json(folder + "frames.json", new[] { -2, 0, 2 }.Select(k =>
            ClothFrame.ScaleFrame(matrix, new[] { 1, 1, k }, 1.75f)));
        fixtures.Bytes(folder + "renamed.bnk", CharacterCopy.RenameSoundBank(
            "BKHD0123456789abcdef"u8.ToArray(), "cs_c1234.bnk", "c1234", "c5678"));
    }

    private static void LinkedRows(Fixtures fixtures, string folder)
    {
        var data = new Dictionary<string, Param>();
        var rows = new List<object>();
        void Add(string table, int id, params (string Key, object Value)[] values)
        {
            if (!data.TryGetValue(table, out var param))
            {
                var xml = table == "AtkParam_Npc" ? "AtkParam" : table;
                var path = Path.Join(fixtures.Directory, "..", "..", "..", "..", "..", "src",
                    "Smithbox.Data", "Assets", "PARAM", "ER", "Defs", xml + ".xml");
                data[table] = param = new Param(PARAMDEF.XmlDeserialize(path, false), false, 0);
            }
            var row = new Param.Row(id, null, param);
            param.AddRow(row);
            foreach (var (name, value) in values)
            {
                var column = param[name];
                column.SetValue(row, Convert.ChangeType(value, column.GetValue(row).GetType()));
            }
            rows.Add(new { Param = table, Id = id, Fields = values.ToDictionary(t => t.Key, t => t.Value) });
        }
        Add("NpcParam", 12340000, ("hitHeight", 1.5f), ("lockCameraParamId", 10), ("behaviorVariationId", 12340));
        Add("NpcParam", 12340001, ("hitRadius", 0.75f), ("lockCameraParamId", 10), ("behaviorVariationId", 12341),
            ("normalChangeTexChrId", 9999));
        Add("NpcParam", 12340002, ("normalChangeModelId", 9876), ("hitHeight", 5f));
        Add("NpcParam", 98760000, ("lockCameraParamId", 10), ("behaviorVariationId", 12340), ("normalChangeAnimChrId", 1234));
        Add("NpcParam", 98760001, ("normalChangeModelId", 1234), ("hitHeight", 6f));
        Add("NpcThinkParam", 12340001);
        Add("BehaviorParam", 112340001, ("variationId", 12340), ("refType", 0), ("refId", 50));
        Add("BehaviorParam", 112340002, ("variationId", 12340), ("refType", 1), ("refId", 5000));
        Add("BehaviorParam", 112341002, ("variationId", 12341), ("refType", 0), ("refId", 50));
        Add("BehaviorParam", 112341003, ("variationId", 12341), ("refType", 0), ("refId", 75));
        Add("BehaviorParam", 112341004, ("variationId", 12341), ("refType", 0), ("refId", 99));
        Add("AtkParam_Npc", 50, ("hit0_Radius", 0.125f), ("hit15_Radius", 3.5f));
        Add("AtkParam_Npc", 51);
        Add("AtkParam_Npc", 75, ("hit0_Radius", 1.0f));
        Add("AtkParam_Npc", 99, ("hit0_Radius", 2.0f));
        Add("BulletParam", 1, ("atkId_Bullet", 75));
        Add("LockCamParam", 10, ("camDistTarget", 12.5f), ("chrOrgOffset_Y", 1.25f));
        Add("LockCamParam", 11);

        string Character(int id) => $"c{id / 10000:D4}";
        var groups = new CharacterParamGroups();
        var direct = CharacterParamScale.Plan(data, "c1234", Character, 1.75f, groups);
        foreach (var (row, values) in CharacterScale.PlanNpcParamEdits(data["NpcParam"], "c1234", Character, 1.75f))
            foreach (var (field, value) in values)
                direct.Edits.Add(new("NpcParam", row, field, value));
        var copy = CharacterParamScale.PlanCopy(data, "c1234", "c5678", Character, 1.75f, groups, true);
        static object Plan(CharacterParamPlan plan) => new
        {
            Copies = plan.Copies.Select(c => new { c.Param, Id = c.Source.ID, c.NewId, c.Fields }),
            Edits = plan.Edits.Select(e => new { e.Param, Id = e.Row.ID, e.Field, e.Value }),
        };
        fixtures.Json(folder + "params.json", new { Rows = rows, Direct = Plan(direct), Copy = Plan(copy) });
    }
}
