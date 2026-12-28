using System.Numerics;
using System.Text;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity;

public sealed class MaptoolsAssetVariant : IFixtureGenerator
{
    public string Crate => "ed-maptools";
    private const Binder.Format Full = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression;
    private static BinderFile Entry(int id, string path, byte[] bytes) => new(Binder.FileFlags.Flag1, id, path, bytes);

    private static byte[] Flver(string id, string path, params string[] textures)
    {
        FLVER2.Texture Tex(string value) => new("g_Diffuse", value, Vector2.One,
            FLVER2.Texture.TilingType.Repeat, FLVER2.Texture.TilingType.Repeat, 0, 0, 0);

        var model = new FLVER2
        {
            Materials = [
                new() { Name = id + "_body", MTD = path, GXIndex = -1, Textures = textures.Select(Tex).ToList() },
                new() { Name = "Unchanged", MTD = "Common.matxml", GXIndex = -1, Textures = [Tex(textures[0])] }
            ]
        };
        model.Header.Unk68 = 4;
        return model.Write();
    }

    private static byte[] Binder4(params BinderFile[] files) =>
        new BND4 { Version = "07D7R6", Format = Full, Unicode = true, Files = [..files] }.Write();
    private static byte[] Binder3(params BinderFile[] files) =>
        new BND3 { Version = "07D7R6", Format = Full, Files = [..files] }.Write();

    public void Generate(Fixtures fixtures)
    {
        var dds = File.ReadAllBytes(Path.Combine(fixtures.Directory, "../../../ed-texture/tests/fixtures/ui_project/images/small.dds"));
        TPF.Texture Texture(string name) => new(name, 9, 0, dds, TPF.TPFPlatform.PC);
        byte[] Container(params string[] names)
        {
            var package = new TPF { Platform = TPF.TPFPlatform.PC, Encoding = 1, Flag2 = 3 };
            foreach (var s in names) package.Textures.Add(Texture(s));
            return package.Write();
        }
        void Record(string file, byte[] data) => fixtures.Bytes("variant/" + file, data);
        // Match the model of the two assets in the Map Editor's page_project.
        Record("aeg.map", Binder4(Entry(0, @"N:\aeg001\AEG001_001.flver",
            Flver("AEG001_001", @"N:\matxml\AEG001_001_Ice.matxml", @"N:\asset\common.tga"))));
        const string old = "aeg001_379", next = "aeg999_045";
        var model = Flver("AEG001_379", @"N:\matxml\AEG001_379_Ice.matxml", @"N:\asset\AET012\AET012_343\AET012_343_a.tga",
            @"N:\asset\aeg001_379.tga", @"N:\asset\common.tga");
        var loose = Encoding.Unicode.GetBytes("root_AEG001_379_A aeg001_379 00");
        var binder = Binder4(Entry(0, @"N:\aeg001\AEG001_379.flver", model),
            Entry(7, "aeg001_379.nested", Binder3(Entry(21, "Aeg001_379.hkx", loose))),
            Entry(8, "other.hkx", [1,2,3]));
        Record("aeg.before", binder);
        var renamed = AssetVariantFork.Rename(binder, old, next);
        Record("aeg.renamed", renamed);
        Record("aeg.after", AssetVariantFork.RetargetMaterials(renamed,
            new Dictionary<string,string>{{ "aeg001_379_ice","AEG999_045_Stone" }},
            new Dictionary<string,string>{{ "aet012_343","aet998_777" }}));
        var package = Container("AET012_343_a", "aet012_343_n", "common");
        Record("tpf.before", package);
        Record("tpf.after", AssetVariantFork.RenameTpf(package, "aet012_343","aet998_777"));
        const string obj="o120045", variant="o990009";
        var objectModel=Flver(obj, @"N:\mtd\o120045_Ice.mtd", @"N:\data\Model\obj\o12\o120045\tex\o120045_a.tga", "stone_n.tga");
        var objectBinder=Binder4(Entry(0,@"N:\obj\o12\O120045\o120045.flver",objectModel),
            Entry(100,@"N:\obj\o12\o120045.tpf",Container("o120045_a","o120045_s")),
            Entry(300,@"N:\obj\o12\e120045.edge",Encoding.ASCII.GetBytes("O120045 o120045")));
        var forks = new List<ObjectVariantFork.TextureFork>
        {
            new(){ OldName="o120045_a",NewName="o990009_a" },
            new(){ OldName="o120045_s",NewName="o990009_s",KeepOld=true },
            new(){ OldName="stone_n",NewName="o990009_stone_n",Data=Texture("stone_n") }
        };
        Record("object.before",objectBinder);
        Record("object.after",ObjectVariantFork.Fork(objectBinder,obj,variant,
            new Dictionary<string,string>{{"O120045_ICE","o990009_Frost"}},forks));
        var bare=Binder3(Entry(0, @"N:\obj\o1101.flver", Flver("o1101","base.mtd","stone_a.tga")),
            Entry(100,"o1101.hkx",loose), Entry(200,"other.bin",[2,7]));
        Record("bare.before",bare);
        Record("bare.after",ObjectVariantFork.Fork(bare,"o1101","o9999",new Dictionary<string,string>(),
            [new(){OldName="stone_a",NewName="o9999_stone_a",Data=Texture("stone_a")}]));
        fixtures.Json("variant/names.json",new {
            AssetRow=AssetVariantFork.ParamRowId(old),
            ObjectRow=AssetVariantFork.ParamRowId(obj),
            Names=AssetVariantFork.MaterialShortNames(binder),
            Aet=AssetVariantFork.AetPath(AssetVariantLayout.Aeg,"aet012_343",false),
            Low=AssetVariantFork.AetPath(AssetVariantLayout.Ac6Environment,"aet999_007",true),
            Paths=Enum.GetValues<AssetVariantLayout>().Select(layout=>AssetVariantFork.PathOf(layout,layout==AssetVariantLayout.Object?obj:old,
                AssetVariantFork.ModelSuffix(layout)))
        });
    }
}
