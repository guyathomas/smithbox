using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ModelEditor;
using StudioCore.Interface;
using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using static SoulsFormats.FLVER;

namespace Smithbox.Parity.VisualModelTransferExportFixtures;

/// <summary>
/// Small random models: what Data Transfer takes out of them, what they are like after it put data into them, and their OBJ files.
/// </summary>
public sealed class VisualModelTransferExport : IFixtureGenerator
{
    private const BindingFlags Own = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;

    public string Crate => "ed-model";

    private static readonly string[] Names = ["Master", "Hand", "Body", "hand", "", "Cloth", "Cloth_1", "Skin", "Skin A/B", "Tail"];
    private static readonly string[] Paths = ["", " ", "N:/a/b/cloth_a.tif", "skin_n.tif", "noextension", "N:/x.y/dot.ted.tif"];

    private readonly Random Random = new(20261226);

    private T Pick<T>(IReadOnlyList<T> from) => from[Random.Next(from.Count)];
    private bool Maybe(int of) => Random.Next(of) == 0;
    private float Number() => Random.Next(6) switch { 0 => 0, 1 => -0.0f, 2 => Random.Next(-3, 4), 3 => Random.NextSingle() * 1e-5f, 4 => Random.NextSingle() * 1e6f, _ => Random.NextSingle() * 4 - 2 };
    private Vector3 Vector() => new(Number(), Number(), Number());

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(VisualModelTransferExport).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = assets;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(assets, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        LOC.Setup();
        LOC.Load();

        // Without a window nothing is drawn
        var app = (StudioCore.Smithbox)RuntimeHelpers.GetUninitializedObject(typeof(StudioCore.Smithbox));
        app.CurrentBackend = RenderingBackend.OpenGL;
        StudioCore.Smithbox.Instance = app;

        var models = Enumerable.Range(0, 24).Select(_ => Model().Write()).ToList();
        fixtures.Json("transfer_export.json", new
        {
            Models = models.Select(Convert.ToBase64String),
            Extracts = Enumerable.Range(0, 60).Select(_ => Extract(models)).ToList(),
            Copies = Enumerable.Range(0, 200).Select(_ => Copy(models)).ToList(),
            Objs = Enumerable.Range(0, 80).Select(_ => Obj(models)).ToList()
        });
    }

    private object Extract(List<byte[]> models)
    {
        var index = Random.Next(models.Count);
        var (flver, dummies, materials) = Taken(models[index]);
        var file = ModelDataTransfer.Extract(flver, dummies.Select(i => flver.Dummies[i]), materials.Select(i => flver.Materials[i]), "c1000", "SDT");
        return new { Model = index, Dummies = dummies, Materials = materials, Json = ModelDataTransfer.ToJson(file) };
    }

    private (FLVER2, List<int> Dummies, List<int> Materials) Taken(byte[] model)
    {
        var flver = FLVER2.Read(model);
        List<int> Some(int count) => Enumerable.Range(0, count).Where(_ => !Maybe(4)).ToList();
        return (flver, Some(flver.Dummies.Count), Some(flver.Materials.Count));
    }

    private object Copy(List<byte[]> models)
    {
        var (source, dummies, materials) = Taken(Pick(models));
        var data = ModelDataTransfer.Extract(source, dummies.Select(i => source.Dummies[i]), materials.Select(i => source.Materials[i]), Maybe(5) ? null : "c1010", "SDT");
        // What only a file that somebody wrote has
        foreach (var dummy in data.Dummies.Where(_ => Maybe(8)))
        {
            dummy.Color = Maybe(2) ? null : [1, 2];
            dummy.Position = Maybe(2) ? null : [1, 2, 3, 4];
            dummy.Upward = [1];
            dummy.ParentBone = Maybe(2) ? null : "Nowhere";
        }
        foreach (var material in data.Materials.Where(_ => Maybe(8)))
        {
            material.Name = Maybe(2) ? null : material.Name;
            material.MTD = null;
            foreach (var texture in material.Textures)
                (texture.ParamName, texture.TilingScale) = (null, Maybe(2) ? null : [3]);
            foreach (var item in material.GX?.Items ?? [])
                item.Data = Maybe(2) ? null : Maybe(2) ? "not base64!" : " AQ ID\n";
        }
        var options = new TransferOptions
        {
            MissingBone = Pick([TransferMissingBone.Skip, TransferMissingBone.TopLevel]),
            MaterialMode = Pick([TransferMaterialMode.AddRenamed, TransferMaterialMode.ReplaceSameName]),
            RefIdOffset = Pick([0, 0, 100, -5, 32700]), CopyGx = !Maybe(3)
        };
        var json = ModelDataTransfer.ToJson(data);

        var index = Random.Next(models.Count);
        var flver = FLVER2.Read(models[index]);
        var view = (ModelEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ModelEditorView));
        var container = new ModelContainer(view, null, "c1000");
        typeof(ModelContainer).GetProperty("Flver").SetValue(container, flver);
        void Add(object one, ModelEntityType type) => container.Objects.Add(new ModelEntity(null, container, one, type));
        flver.Dummies.ForEach(d => Add(d, ModelEntityType.Dummy));
        flver.Materials.ForEach(m => Add(m, ModelEntityType.Material));
        flver.Nodes.ForEach(n => Add(n, ModelEntityType.Node));
        flver.Meshes.ForEach(m => Add(m, ModelEntityType.Mesh));
        container.RefreshTypeLists();

        var action = (ViewportCompoundAction)ModelDataTransfer.BuildImport(view, null, container, ModelDataTransfer.FromJson(json, out _), options, out var report);
        foreach (var child in action?.Children ?? [])
            Do(child, container, flver);
        return new
        {
            Model = index, Data = json,
            MissingBone = options.MissingBone.ToString(), Materials = options.MaterialMode.ToString(), options.RefIdOffset, options.CopyGx,
            action?.Label, report.DummiesAdded, report.MaterialsAdded, report.MaterialsReplaced, report.GxListsAdded, report.SkippedDummies,
            Result = Convert.ToBase64String(flver.Write())
        };
    }

    /// <summary>Does what the action does to the model. The action itself needs an open view.</summary>
    private static void Do(ViewportAction action, ModelContainer container, FLVER2 flver)
    {
        object Get(object of, string name) => of.GetType().GetField(name, Own)?.GetValue(of) ?? of.GetType().GetProperty(name, Own)?.GetValue(of);
        switch (action)
        {
            case ModelPropertyChangeAction change:
                foreach (var one in (IEnumerable)Get(change, "Changes"))
                    ((PropertyInfo)Get(one, "Property")).SetValue(Get(one, "ChangedObj"), Get(one, "NewValue"));
                break;
            case AddModelObjectAction add:
                var added = (ModelEntity)Get(add, "Added");
                container.Objects.Add(added);
                if (added.WrappedObject is Dummy dummy)
                    flver.Dummies.Add(dummy);
                else
                    flver.Materials.Add((FLVER2.Material)added.WrappedObject);
                ((Action<ModelContainer, IndexChangeRecord>)Get(add, "ApplyLinks"))?.Invoke(container, new IndexChangeRecord());
                break;
            default:
                action.Execute();
                break;
        }
    }

    private object Obj(List<byte[]> models)
    {
        var index = Random.Next(models.Count);
        var flver = FLVER2.Read(models[index]);
        var (forward, up) = (Pick(Enum.GetValues<ModelExportAxis>()), Pick(Enum.GetValues<ModelExportAxis>()));
        while (!FlverToObj.AreAxesValid(forward, up))
            up = Pick(Enum.GetValues<ModelExportAxis>());
        var (x, y, z, flip) = (Maybe(2), Maybe(2), Maybe(2), Maybe(2));
        var wanted = flver.Meshes.Select(_ => !Maybe(4)).ToArray();
        var folder = Directory.CreateTempSubdirectory("obj").FullName;
        FlverToObj.Convert(flver, Path.Join(folder, "c1000.obj"), null, flip, FlverToObj.BuildTransform(forward, up, x, y, z), wanted);
        return new
        {
            Model = index, Forward = (int)forward, Up = (int)up, Mirror = new[] { x, y, z }, Flip = flip, Wanted = wanted,
            Obj = File.ReadAllText(Path.Join(folder, "c1000.obj")), Mtl = File.ReadAllText(Path.Join(folder, "c1000.mtl"))
        };
    }

    private FLVER2 Model()
    {
        var flver = new FLVER2 { Skeletons = new FLVER2.SkeletonSet() };
        flver.Header.Version = 0x2001A;
        for (var i = Random.Next(3); i > 0; i--)
        {
            var list = new FLVER2.GXList { TerminatorID = Maybe(2) ? int.MaxValue : -1, TerminatorLength = 0 };
            for (var j = Random.Next(3); j > 0; j--)
                list.Add(new FLVER2.GXItem(Pick(["GX00", "GXMD"]), 100 + Random.Next(2), [.. Enumerable.Range(0, Random.Next(3) * 4).Select(_ => (byte)Random.Next(2))]));
            flver.GXLists.Add(list);
        }
        for (var i = Random.Next(5); i > 0; i--)
        {
            var material = new FLVER2.Material { Name = Pick(Names), MTD = $"N:\\{Pick(Names)}.mtd", GXIndex = Random.Next(-1, flver.GXLists.Count), Index = flver.Materials.Count };
            for (var j = Random.Next(3); j > 0; j--)
            {
                material.Textures.Add(new FLVER2.Texture(Pick(["g_Diffuse", "x_ALBEDOMap", "g_Bumpmap"]), Pick(Paths), new Vector2(Number(), 2),
                    (FLVER2.Texture.TilingType)Random.Next(6), (FLVER2.Texture.TilingType)Random.Next(6), Number(), 0, 1));
            }
            flver.Materials.Add(material);
        }
        for (var i = Random.Next(1, 7); i > 0; i--)
        {
            flver.Nodes.Add(new Node { Name = Pick(Names), ParentIndex = -1, Translation = Vector(), Scale = Vector3.One, Flags = Pick([(Node.NodeFlags)0, (Node.NodeFlags)1, (Node.NodeFlags)4, (Node.NodeFlags)8]) });
        }
        for (var i = Random.Next(6); i > 0; i--)
        {
            flver.Dummies.Add(new Dummy
            {
                ReferenceID = Pick<short>([1, 100, 200, -3]), ParentBoneIndex = (short)Random.Next(-1, flver.Nodes.Count), AttachBoneIndex = (short)Random.Next(-1, flver.Nodes.Count),
                Position = Vector(), Forward = Vector(), Upward = Vector3.UnitY, Color = Color.FromArgb(Random.Next(256), Random.Next(256), 0, 9),
                FollowAttachBone = Maybe(2), UseUpwardVector = Maybe(2), Unk30 = Random.Next(9), Unk34 = Random.Next(9)
            });
        }
        flver.BufferLayouts.Add([new(LayoutType.Float3, LayoutSemantic.Position), new(LayoutType.Float4, LayoutSemantic.Normal)]);
        flver.BufferLayouts.Add([new(LayoutType.Float3, LayoutSemantic.Position), new(LayoutType.Float4, LayoutSemantic.Normal), new(LayoutType.Float2, LayoutSemantic.UV)]);
        for (var i = Random.Next(4); i > 0; i--)
        {
            var layout = Random.Next(2);
            var mesh = new FLVER2.Mesh { MaterialIndex = Random.Next(-1, flver.Materials.Count + 1), NodeIndex = 0 };
            mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(layout));
            var count = Random.Next(9);
            for (var j = 0; j < count; j++)
            {
                var vertex = new Vertex { Position = Vector(), Normal = Maybe(4) ? Vector3.Zero : Vector() };
                if (layout == 1)
                    vertex.UVs.Add(new Vector3(Number(), Number(), 0));
                mesh.Vertices.Add(vertex);
            }
            for (var j = Random.Next(3); j > 0; j--)
            {
                var strip = Maybe(2);
                var indices = Enumerable.Range(0, count == 0 ? 0 : Random.Next(4) * 3).Select(_ => strip && Maybe(6) ? 0xFFFF : Random.Next(count));
                mesh.FaceSets.Add(new FLVER2.FaceSet { Flags = Maybe(2) ? FLVER2.FaceSet.FSFlags.None : FLVER2.FaceSet.FSFlags.LodLevel1, TriangleStrip = strip, Indices = [.. indices] });
            }
            flver.Meshes.Add(mesh);
        }
        return flver;
    }
}
