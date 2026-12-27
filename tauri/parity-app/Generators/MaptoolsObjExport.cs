using System.Numerics;
using System.Reflection;
using System.Text.Json;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using LayoutMember = SoulsFormats.FLVER.LayoutMember;
using LayoutSemantic = SoulsFormats.FLVER.LayoutSemantic;
using LayoutType = SoulsFormats.FLVER.LayoutType;

namespace Smithbox.Parity.MaptoolsObjExportFixtures;

/// <summary>
/// The OBJ and MTL of a made-up model that is placed several times, with different options and for games that keep the node of
/// a normal and ones that don't.
/// </summary>
public sealed class MaptoolsObjExport : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    private static readonly (string Name, Matrix4x4 World)[] Placed =
    [
        ("AEG010 #1", Matrix4x4.Identity),
        ("part", Matrix4x4.CreateScale(1, 2, 0.5f) * Matrix4x4.CreateRotationY(0.7f) * Matrix4x4.CreateTranslation(10.25f, -3, 1234.5f)),
        ("part", Matrix4x4.CreateScale(-1, 1, 1) * Matrix4x4.CreateRotationX(-1.1f) * Matrix4x4.CreateTranslation(1e-6f, 1e9f, 0.1f)),
        (" ", Matrix4x4.CreateScale(0, 1, 1)),
    ];

    public void Generate(Fixtures fixtures)
    {
        var data = Model().Write();
        fixtures.Bytes("obj_export/model.flver", data);
        var cases = new List<object>();
        foreach (var game in new[] { ProjectType.ER, ProjectType.DS1 })
        {
            foreach (var (flip, mirror, centre) in new[] { (true, false, Vector3.Zero), (false, true, new Vector3(1.5f, -20, 300)) })
            {
                var (obj, mtl) = Export(game, data, flip, mirror, centre);
                cases.Add(new { game = game.ToString(), flip, mirror, centre = new[] { centre.X, centre.Y, centre.Z }, obj, mtl });
            }
        }
        var placed = Placed.Select(part => new { name = part.Name, world = Numbers(part.World) });
        fixtures.Bytes("obj_export/cases.json",
            JsonSerializer.SerializeToUtf8Bytes(new { placed, cases }, new JsonSerializerOptions { WriteIndented = true }));
    }

    private static float[] Numbers(Matrix4x4 m) =>
        [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];

    private static (string Obj, string Mtl) Export(ProjectType game, byte[] data, bool flip, bool mirror, Vector3 centre)
    {
        var folder = Directory.CreateTempSubdirectory("obj-export").FullName;
        try
        {
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
            var parts = Placed.Select(part => new MapExtractionPart
            {
                EntityName = part.Name, ModelName = "aeg010_001", ContainerPath = "a.bnd", EntryPath = "a.flver", World = part.World,
                Meshes = [.. Enumerable.Range(0, 5).Select(Mesh)],
            }).ToList();
            var options = new MapExtractionOptions(folder, "out", true, true, MapExtractionTextureFormat.PNG, flip, mirror, true);
            var exporter = new MapObjExporter(project, options, parts, centre);
            Field<Dictionary<string, FLVER2>>(exporter, "FlverCache")["a.bnd|a.flver"] = FLVER2.Read(data);
            Field<Dictionary<string, Dictionary<string, TPF.Texture>>>(exporter, "TextureCache")["a.tpf"] = new()
            {
                ["wall_a"] = new TPF.Texture("wall_a", 0, 0, Dds(255), TPF.TPFPlatform.PC),
                ["glass_a"] = new TPF.Texture("glass_a", 0, 0, Dds(249), TPF.TPFPlatform.PC),
                ["wall #n"] = new TPF.Texture("wall #n", 0, 0, Dds(0), TPF.TPFPlatform.PC),
            };
            if (!exporter.Run(CancellationToken.None, out var path))
                throw new InvalidOperationException("Nothing was written");
            return (Text(path), Text(Path.ChangeExtension(path, ".mtl")));
        }
        finally
        {
            Directory.Delete(folder, true);
        }
    }

    private static string Text(string path) => File.ReadAllText(path).Replace("\r\n", "\n");

    private static MapExtractionMeshInfo Mesh(int index)
    {
        var info = new MapExtractionMeshInfo { MaterialIndex = index };
        MapExtractionTextureRef Texture(string name) => new(name, "a.tpf");
        if (index == 0)
        {
            info.Textures[MapExtractionTextureSlot.Albedo] = Texture("wall_a");
            info.Textures[MapExtractionTextureSlot.Normal] = Texture("wall #n");
        }
        if (index == 1)
        {
            info.Textures[MapExtractionTextureSlot.Albedo] = Texture("glass_a");
            info.Textures[MapExtractionTextureSlot.Specular] = Texture("wall_a");
            info.Textures[MapExtractionTextureSlot.Emissive] = Texture("glass_a");
        }
        return info;
    }

    private static T Field<T>(MapObjExporter exporter, string name) =>
        (T)typeof(MapObjExporter).GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)!.GetValue(exporter)!;

    /// <summary>One pixel of R8G8B8A8.</summary>
    private static byte[] Dds(byte alpha)
    {
        var dds = new byte[132];
        void Int(int at, uint value) => BitConverter.GetBytes(value).CopyTo(dds, at);
        "DDS "u8.CopyTo(dds);
        Int(4, 124);
        Int(8, 0x1007);
        Int(12, 1);
        Int(16, 1);
        Int(76, 32);
        Int(80, 0x41);
        Int(88, 32);
        Int(92, 0xFF);
        Int(96, 0xFF00);
        Int(100, 0xFF0000);
        Int(104, 0xFF000000);
        Int(108, 0x1000);
        dds[131] = alpha;
        return dds;
    }

    private static FLVER2 Model()
    {
        var flver = new FLVER2();
        flver.Header.Version = 0x2001A;
        flver.Skeletons = new FLVER2.SkeletonSet();
        foreach (var name in new[] { "wall", "glass (x)", "wall" })
            flver.Materials.Add(new FLVER2.Material { Name = name, MTD = "a.mtd", GXIndex = -1 });
        flver.Nodes.Add(new FLVER.Node { Name = "root", Translation = new(0, 1, 0), Rotation = new(0.1f, 0.2f, 0.3f), Scale = Vector3.One });
        flver.Nodes.Add(new FLVER.Node { Name = "leaf", ParentIndex = 0, Translation = new(2, 0, 0), Scale = new(1, 3, 1) });
        flver.Nodes.Add(new FLVER.Node { Name = "flipped", Translation = new(0, 0, 5), Scale = new(1, 1, -1) });

        foreach (var normal in new[] { LayoutType.Float4, LayoutType.UByte4, LayoutType.Color })
        {
            var layout = new FLVER2.BufferLayout();
            layout.Add(new LayoutMember(LayoutType.Float3, LayoutSemantic.Position));
            layout.Add(new LayoutMember(normal, LayoutSemantic.Normal));
            if (normal != LayoutType.Color)
                layout.Add(new LayoutMember(LayoutType.Float2, LayoutSemantic.UV));
            flver.BufferLayouts.Add(layout);
        }

        // By layout, material, node, whether it is skinned, and the node beside the normals
        foreach (var (layout, material, node, skinned, inNormal) in new[]
                 { (0, 0, 1, false, 0), (1, 1, 0, false, 1), (2, 2, 2, false, 2), (0, 7, -1, false, 9), (1, 0, 1, true, 1) })
        {
            var mesh = new FLVER2.Mesh { UseBoneWeights = skinned, MaterialIndex = material, NodeIndex = node };
            mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(layout));
            for (var i = 0; i < 5; i++)
            {
                mesh.Vertices.Add(new FLVER.Vertex
                {
                    Position = new Vector3(i * 0.3f, i % 2, material / 3f),
                    Normal = i == 1 ? Vector3.Zero : Vector3.Normalize(new Vector3(i, 1, -2)),
                    NormalW = i == 4 ? 200 : inNormal,
                    UVs = [new Vector3(i / 7f, 1 - i * 0.25f, 0)],
                });
            }
            mesh.FaceSets.Add(new FLVER2.FaceSet { Flags = FLVER2.FaceSet.FSFlags.LodLevel1, Indices = [0, 1, 2] });
            if (layout != 2)
                mesh.FaceSets.Add(new FLVER2.FaceSet { TriangleStrip = layout == 0, Indices = layout == 0 ? [0, 1, 2, 3, 65535, 2, 3, 4] : [0, 1, 2, 2, 3, 4] });
            flver.Meshes.Add(mesh);
        }
        return flver;
    }
}
