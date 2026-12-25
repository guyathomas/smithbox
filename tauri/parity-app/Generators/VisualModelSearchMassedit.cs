using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.ModelEditor;
using StudioCore.Interface;
using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using static SoulsFormats.FLVER;

namespace Smithbox.Parity.VisualModelSearchMasseditFixtures;

/// <summary>
/// What searches of the Model Editor find in a small model, and what Mass Edit plans for what it finds. The model has all kinds
/// of values.
/// </summary>
public sealed class VisualModelSearchMassedit : IFixtureGenerator
{
    public string Crate => "ed-model";

    private static readonly string[] Objects = ["", "", "", "mat", "Bone", "node", "Mesh", "1", "100", "hand", "Header", "#1", "zzz"];
    private static readonly string[] Values =
        ["", "1", "0", "-1", "1.0", "100", "True", "false", "Mesh", "Bone", "Disabled, Bone", "a.tif", "0, 1, 0", "1, 2", "2.5", "+3", "1e2", " 4 ", "Texture", "255", "nope"];
    private static readonly string[] Operands =
        ["", "1", "0", "2", "-3", "2.5", "1e39", "1e400", "300", "70000", "-1, 2, 3", "<1, 2, 3>", "(4, 5)", "10, 20, 30", "1, 2, 3, 4", "1, 2, 3, 400", "true", "FALSE", "Bone", "bone, mesh", "9", "HAND", "a", ".tif", " x ", "3000000000", "-0.5", "nope"];

    private readonly Random Random = new(20261225);

    private T Pick<T>(IReadOnlyList<T> from) => from[Random.Next(from.Count)];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(VisualModelSearchMassedit).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = assets;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(assets, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        LOC.Setup();
        LOC.Load();

        var data = Model().Write();
        var flver = FLVER2.Read(data);
        var objects = ModelQueryMatcher.GetObjects(flver).ToList();
        // `Dynamic` is `UseBoneWeights` as a number, which the port has once
        var paths = objects.SelectMany(o => ModelQueryMatcher.GetFields(o.Object)).Select(f => f.Name).Distinct().Where(p => p != "Dynamic").ToList();
        var parts = paths.Select(p => p.Split('.')[^1]).Concat(["Bone", "index", "textures[0]", "Min", "zzz"]).Distinct().ToList();

        var searches = new List<object>();
        foreach (var path in paths)
            AddSearch(searches, objects, new ModelQuery("", "", path, "", true, ModelQueryComparison.Contains, ""));
        while (searches.Count < 700)
        {
            var field = Random.Next(3) switch { 0 => "", 1 => Pick(paths), _ => Pick(parts) };
            var comparison = (ModelQueryComparison)Random.Next(8);
            AddSearch(searches, objects, new ModelQuery("", Pick(Objects), field, Pick(Values), Random.Next(2) == 0, comparison, Pick(Values)));
        }

        var edits = new List<object>();
        while (edits.Count < 700)
        {
            var filter = new ModelMassEditFilter
            {
                Kind = Random.Next(2) == 0 ? null : (ModelQueryObjectKind)Random.Next(5),
                ObjectText = Pick(Objects), Exact = Random.Next(4) == 0,
                Conditions = Enumerable.Range(0, Random.Next(3)).Select(_ => new ModelMassEditCondition(
                    Random.Next(3) == 0 ? "" : Pick(parts), false, (ModelQueryComparison)Random.Next(8), Pick(Values), Pick(Values))).ToList()
            };
            AddEdit(edits, objects, filter, paths);
        }
        fixtures.Json("search_massedit.json", new { Model = Convert.ToBase64String(data), Fields = Editable(objects), Searches = searches, Edits = edits });
    }

    private static string Label(ModelQueryObjectKind kind, object one, int index)
        => $"{ModelQueryMatcher.GetKindName(kind)} {ModelQueryMatcher.GetObjectName(kind, one, index)}".TrimEnd();

    private static string Label(ModelQueryObjectKind kind, object one, int index, string match)
        => string.IsNullOrEmpty(match) ? Label(kind, one, index) : $"{Label(kind, one, index)}  {match}";

    private static bool IsDynamic(string text) => text.Contains("Dynamic = ");

    private static void AddSearch(List<object> searches, List<(ModelQueryObjectKind Kind, int Index, object Object)> objects, ModelQuery query)
    {
        if (!query.MatchesObjects)
            return;
        var found = new List<string>();
        foreach (var (kind, index, one) in objects)
        {
            if (ModelQueryMatcher.MatchObject(query, kind, ModelQueryMatcher.GetObjectName(kind, one, index)) && ModelQueryMatcher.MatchFields(query, one, out var match))
                found.Add(Label(kind, one, index, match));
        }
        if (!found.Any(IsDynamic))
        {
            searches.Add(new
            {
                query.Object, query.Field, query.Value, query.Value2, Comparison = query.Comparison.ToString(), query.Exact, Found = found
            });
        }
    }

    private void AddEdit(List<object> edits, List<(ModelQueryObjectKind Kind, int Index, object Object)> objects, ModelMassEditFilter filter, List<string> paths)
    {
        var matches = new List<ModelQueryMatch>();
        var found = new List<string>();
        foreach (var (kind, index, one) in objects)
        {
            if (filter.MatchObject(kind, one, ModelQueryMatcher.GetObjectName(kind, one, index)) && filter.MatchFields(one, out var match))
            {
                matches.Add(new ModelQueryMatch(null, default, "c1000", kind, index, one, Label(kind, one, index)));
                found.Add(Label(kind, one, index, match));
            }
        }
        if (matches.Count == 0 || found.Any(IsDynamic))
            return;

        // Rather fields that the matches have
        var own = matches.SelectMany(m => ModelQueryMatcher.GetFields(m.Object)).Select(f => f.Name).Distinct().Where(paths.Contains).ToList();
        var steps = new List<ModelMassEditStep>();
        for (var count = Random.Next(3); count >= 0; count--)
        {
            var field = steps.Count > 0 && Random.Next(2) == 0 ? steps[^1].Field : Random.Next(12) == 0 ? Pick(paths) : Pick(own);
            var one = matches.Select(m => ModelMassEditFields.TryResolve(m.Object, field, out var target) ? target.Property : null).FirstOrDefault(p => p != null);
            var kind = one == null ? ModelMassEditFieldKind.ReadOnly : ModelMassEditFields.GetKind(one);
            var operators = ModelMassEditFields.GetOperators(kind);
            // The page offers no other ones
            if (kind is ModelMassEditFieldKind.ReadOnly || operators.Count == 0)
                operators = [ModelMassEditOperator.Set];
            // Enum.ToObject cuts a number that is out of range, and takes one without a name, which the port refuses
            var operands = kind is ModelMassEditFieldKind.Enum ? Operands.Where(o => o is not ("-3" or "300" or "70000" or "3000000000") && (o != "9" || one.Name == "Flags")).ToArray() : Operands;
            steps.Add(new ModelMassEditStep(field, Pick(operators), Pick(operands), Pick(operands)));
        }
        var plan = ModelMassEditPlanner.Plan(matches, steps);
        edits.Add(new
        {
            Kind = filter.Kind?.ToString(), Object = filter.ObjectText, filter.Exact,
            Conditions = filter.Conditions.Select(c => new { c.Field, Comparison = c.Comparison.ToString(), c.Value, c.Value2 }),
            Steps = steps.Select(s => new { s.Field, Operator = s.Operator.ToString(), s.Value, s.Value2 }),
            Found = found, Objects = plan.Objects.Count, plan.Unchanged,
            Changes = plan.Changes.Select(c => $"{c.Match.Label}  {c.Field}: {c.OldText} → {c.NewText}"),
            Skips = plan.Skips.GroupBy(s => s.Reason).Select(g => $"{g.Count()} {g.Key}")
        });
    }

    /// <summary>The fields that a step can set, with how many objects have them</summary>
    private static string[] Editable(List<(ModelQueryObjectKind Kind, int Index, object Object)> objects)
    {
        var fields = new Dictionary<string, (string Kind, int Count)>();
        foreach (var (_, _, one) in objects)
        {
            foreach (var field in ModelQueryMatcher.GetFields(one))
            {
                if (field.Name == "Dynamic" || !ModelMassEditFields.TryResolve(one, field.Name, out var target))
                    continue;
                var kind = ModelMassEditFields.GetKind(target.Property);
                if (kind is not ModelMassEditFieldKind.ReadOnly)
                    fields[field.Name] = (kind.ToString(), fields.GetValueOrDefault(field.Name).Count + 1);
            }
        }
        return fields.OrderBy(f => f.Key, StringComparer.OrdinalIgnoreCase).Select(f => $"{f.Key}: {f.Value.Kind} {f.Value.Count}").ToArray();
    }

    private static FLVER2 Model()
    {
        var flver = new FLVER2();
        flver.Header.Version = 0x2001A;
        flver.Header.BoundingBoxMin = new Vector3(-1, 0, 2.5f);
        foreach (var name in new[] { "mat_0", "Mat_1", "", "Hand" })
        {
            var material = new FLVER2.Material { Name = name, MTD = $"N:\\{name}.mtd", GXIndex = -1, Index = flver.Materials.Count };
            material.Textures.Add(new FLVER2.Texture { ParamName = "g_Diffuse", Path = $"{name}_a.tif", TilingScale = new Vector2(1, 2) });
            if (name != "Hand")
                material.Textures.Add(new FLVER2.Texture { ParamName = "g_Bumpmap", Path = "b.tif" });
            flver.Materials.Add(material);
        }
        foreach (var (name, parent, flags) in new (string, short, int)[] { ("Master", -1, 0), ("Hand", 0, 4), ("", 0, 1), ("Body", 1, 8), ("Hand_L", 1, 6), ("Extra", -1, 12) })
        {
            flver.Nodes.Add(new Node
            {
                Name = name, ParentIndex = parent, Translation = new Vector3(flver.Nodes.Count, 0.1f, 0), Scale = Vector3.One, Flags = (Node.NodeFlags)flags
            });
        }
        foreach (var (id, attach, colour) in new (short, short, Color)[] { (100, 3, Color.FromArgb(255, 1, 2, 3)), (101, -1, Color.FromArgb(0, 255, 0, 255)), (100, 2, Color.White), (1, 1, Color.Black) })
        {
            flver.Dummies.Add(new Dummy
            {
                ReferenceID = id, ParentBoneIndex = 0, AttachBoneIndex = attach, Position = new Vector3(id, attach, 0.25f), Forward = Vector3.UnitX,
                Upward = Vector3.UnitY, Color = colour, FollowAttachBone = attach != -1, UseUpwardVector = id == 100
            });
        }
        var layout = new FLVER2.BufferLayout { new(LayoutType.Float3, LayoutSemantic.Position), new(LayoutType.UByte4, LayoutSemantic.Normal) };
        flver.BufferLayouts.Add(layout);
        foreach (var (material, node, count) in new[] { (0, 1, 3), (1, 2, 6), (3, 1, 4) })
        {
            var mesh = new FLVER2.Mesh { MaterialIndex = material, NodeIndex = node, BoneIndices = [1, 2, count] };
            if (node == 1)
                mesh.BoundingBox = new FLVER2.Mesh.BoundingBoxes { Min = Vector3.Zero, Max = new Vector3(1, 2, 3) };
            mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(0));
            for (var i = 0; i < count; i++)
                mesh.Vertices.Add(new Vertex { Position = new Vector3(i, 0, 0), Normal = Vector3.UnitZ });
            mesh.FaceSets.Add(new FLVER2.FaceSet { Indices = [.. Enumerable.Range(0, count)] });
            flver.Meshes.Add(mesh);
        }
        flver.Skeletons = new FLVER2.SkeletonSet();
        return flver;
    }
}
