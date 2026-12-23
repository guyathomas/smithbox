using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ParamEditor;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamAcAssemblyFixtures;

/// <summary>
/// Designs as C# reads them, whole and damaged; and a small project of Armored Core VI with its design binder, the edits
/// that the AC Assembly tool makes in it, and the binder it saves. The project is also that of the browser tests.
/// </summary>
public sealed class ParamAcAssembly : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string BinderPath = "param/asmparam/asmparam.designbnd.dcx";
    private const string EntryFolder = @"W:\FNR\data\Target\INTERROOT_win64\param\AsmParam\";
    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static;

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(ParamAcAssembly).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The paramdefs are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        fixtures.Json("ac_assembly/designs.json", Files().Select(f => Read(f.Name, f.File)).ToArray());

        var temp = Directory.CreateTempSubdirectory("ParamAcAssembly").FullName;
        try
        {
            var binder = Pack(Entries()).Write(DCXType.DCX_DFLT_11000_44_9_15);
            Directory.CreateDirectory(Path.Join(temp, "project"));
            Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, "game", BinderPath)));
            File.WriteAllBytes(Path.Join(temp, "game", BinderPath), binder);
            fixtures.Bytes($"ac_assembly/project/game/{BinderPath}", binder);

            var regulation = Pack(Params().Select(p => ($"N:\\FNR\\data\\Param\\param\\GameParam\\{p.Name}.param", p.Param.Write())));
            regulation.Version = "16000100";
            regulation.Compression = DCXType.DCX_DFLT_11000_44_9_15;
            fixtures.Bytes("ac_assembly/project/game/regulation.bin", SFUtil.EncryptAC6Regulation(regulation, new byte[16]));

            fixtures.Json("ac_assembly/edits.json", Edit(temp));
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    #region Files

    private static byte[] Text(string text, bool isEnded = true) => Encoding.Unicode.GetBytes(isEnded ? text + "\0" : text);

    private static byte[] Slots(params int[] values) => values.SelectMany(BitConverter.GetBytes).ToArray();

    /// <summary>The records differ in all their bytes, in a way that is easy to compress.</summary>
    private static byte[] Coloring(int records = 14, int more = 0) =>
        Enumerable.Range(0, records * 68 + more).Select(i => i % 68 is >= 8 and < 64 && i % 4 == 3 ? (byte)255 : (byte)(i / 68 * 16 + i % 68)).ToArray();

    private static byte[] Section(string name, int version, byte[] data, long padding = 0)
    {
        var bytes = new byte[32];
        Encoding.Latin1.GetBytes(name).CopyTo(bytes, 0);
        BitConverter.GetBytes(data.Length).CopyTo(bytes, 16);
        BitConverter.GetBytes(version).CopyTo(bytes, 20);
        BitConverter.GetBytes(padding).CopyTo(bytes, 24);
        return [.. bytes, .. data];
    }

    private static byte[] Mark(string text, int size)
    {
        var bytes = new byte[size];
        Encoding.ASCII.GetBytes(text).CopyTo(bytes, 0);
        return bytes;
    }

    private static byte[] Plain(params byte[][] sections) => [.. Mark("---- begin ----", 32), .. sections.SelectMany(s => s), .. Mark("----  end  ----", 32)];

    /// <summary>As C# puts it into the container.</summary>
    private static byte[] Compressed(byte[] plain)
    {
        var design = AcDesign.Read(plain);
        design.Compressed = true;
        design.AsmcVersion = 0x00291222;
        return design.Write();
    }

    private static byte[] With(byte[] file, int offset, int value)
    {
        var copy = file.ToArray();
        BitConverter.GetBytes(value).CopyTo(copy, offset);
        return copy;
    }

    /// <summary>One slot holds a value of another kind, one a part that isn't there.</summary>
    private static readonly int[] Parts =
        [0x10000000 | 1000, 0x10000000 | 2000, 0x60000000 | 7, -1, 0x60000000 | 100, 0x50000000 | 999, 0x70000000 | 300, -1, 20000, 10000, 40000, 30000, 299300, 299100, -1, 0];

    private static byte[] New() => Plain(Section("UgcID", 0, Text("")), Section("DataName", 1, Text("Rookie")), Section("AcName", 0, Text("LOADER 4")),
        Section("Assemble", 3, Slots([.. Parts, 5, 6])), Section("Coloring", 2, Coloring()), Section("Decal", 1, Encoding.ASCII.GetBytes("decals and markings")));

    private static byte[] Old() => Plain(Section("AcName", 0, Text("ナイトフォール")), Section("Assemble", 2, Slots(Parts)), Section("Coloring", 0, Coloring(14, 6)));

    private static IEnumerable<(string Name, byte[] File)> Files()
    {
        var plain = New();
        var compressed = Compressed(plain);
        yield return ("compressed", compressed);
        yield return ("old", Old());
        yield return ("nothing in it", [.. Mark("---- begin ----", 32), .. Mark("----", 4)]);
        yield return ("few slots, little paint", Plain(Section("Assemble", 7, [.. Slots(1, -1, 0x7FFFFFFF, int.MinValue, 0x60000000), 1, 2, 3]), Section("Coloring", 0, Coloring(13, 67))));
        yield return ("texts", Plain(Section("AcName", 0, Text("a\0b")), Section("AcName", 0, Text("second")), Section("DataName", 0, [.. Text("no end", false), 0x41])));
        yield return ("padding", Plain(Section("Strange", -5, [1, 2, 3], 0x0102030405060708), Section("a\0b", 0, [])));
        yield return ("16 letters", Plain(Section("SixteenLettersIn", 1, [9])));
        yield return ("less than it holds", With(compressed, 12, plain.Length - 28));

        yield return ("empty", []);
        yield return ("only a name", Encoding.ASCII.GetBytes("ASMC"));
        yield return ("no container", compressed[..15]);
        yield return ("negative size", With(compressed, 8, -1));
        yield return ("size after the end", With(compressed, 8, compressed.Length - 15));
        yield return ("negative content", With(compressed, 12, -1));
        yield return ("damaged", With(compressed, 16, 0x12345678));
        yield return ("more than it holds", With(compressed, 12, plain.Length + 1));
        yield return ("no header", [.. new byte[32], .. Mark("----  end  ----", 32)]);
        yield return ("short header", Mark("---- begin ----", 31));
        yield return ("no trailer", plain[..^32]);
        yield return ("short trailer", plain[..^29]);
        yield return ("short section", [.. plain[..^32], .. Mark("Extra", 31)]);
        yield return ("negative section", [.. plain[..^32], .. With(Section("Extra", 0, [1]), 16, -1)]);
        yield return ("section after the end", [.. plain[..^32], .. With(Section("Extr\u00e4", 0, [1]), 16, 2)]);
    }

    private static object Read(string name, byte[] file)
    {
        var text = Convert.ToBase64String(file);
        if (!AcDesign.TryRead(file, out var design, out var error))
            return new { Name = name, File = text, Error = error };
        var written = design.Write();
        design.Compressed = false;
        return new
        {
            Name = name,
            File = text,
            design.AssembleVersion,
            Slots = Enumerable.Range(0, design.AssembleSlotCount).Select(design.GetRawSlot).ToArray(),
            Parts = AcAssemblySlot.Known.Select(design.GetSlotId).ToArray(),
            AcName = design.GetString(AcDesign.SectionAcName),
            DataName = design.GetString(AcDesign.SectionDataName),
            Colors = design.HasColoring ? Enumerable.Range(0, AcDesign.ColoringRecordCount).Select(r => Colors(design, r)).ToArray() : [],
            IsSame = written.AsSpan().SequenceEqual(file),
            Plain = Convert.ToBase64String(design.Write())
        };
    }

    private static string Colors(AcDesign design, int record) => Convert.ToHexString(Enumerable.Range(0, 10)
        .Select(c => c < 6 ? design.GetColor(record, c) : design.GetColor(record, c - 6, true))
        .SelectMany(c => new[] { c.X, c.Y, c.Z, c.W }).Select(c => (byte)MathF.Round(c * 255)).ToArray());

    #endregion

    #region Project

    private static BND4 Pack(IEnumerable<(string Name, byte[] File)> entries) => new()
    {
        Files = entries.Select((e, index) => new BinderFile(Binder.FileFlags.Flag1, index, e.Name, e.File)).ToList(),
        Version = "07D7R6"
    };

    /// <summary>Not all are designs, one can't be read, and an ID is there twice. As the game's, they are in the order of their names.</summary>
    private static IEnumerable<(string, byte[])> Entries()
    {
        yield return ($"{EntryFolder}01300.design", Compressed(New())[..^40]);
        yield return ($"{EntryFolder}09990004.design", Compressed(Plain(Section("AcName", 0, Text("")), Section("DataName", 0, Text("Only a data name")))));
        yield return ($"{EntryFolder}1000.design", Old());
        yield return ($"{EntryFolder}1200.design", Compressed(New()));
        yield return ($"{EntryFolder}1200.design.bak", [1, 2, 3]);
        yield return ($"{EntryFolder}1500.design", Compressed(Plain()));
        yield return ($"{EntryFolder}01200.design", Old());
        yield return ($"{EntryFolder}readme.txt", [4, 5]);
    }

    private static Param Make(string name, params (int Id, string Name, (string, int)[] Fields)[] rows)
    {
        var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "AC6", "Defs", $"{name}.xml"), true);
        var param = new Param(def, false, 16000100)
        {
            Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
            Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = 203
        };
        foreach (var (id, title, fields) in rows)
        {
            var row = new Param.Row(id, title, param);
            foreach (var (field, value) in fields)
            {
                var cell = row[field].Value;
                cell.Value = value;
            }
            param.AddRow(row);
        }
        return param;
    }

    private static IEnumerable<(string Name, Param Param)> Params()
    {
        (string, int)[] equipment = [("equip_Wep_Right", 10000), ("equip_Wep_Left", 20000), ("equip_Bolt", 30000), ("equip_Arrow", 0), ("equip_Helm", 1000),
            ("equip_Armer", 2000), ("equip_Gaunt", 3000), ("equip_Leg", -1), ("equip_Booster_Main", 100), ("equip_Fcs", 300), ("equip_Generator", 200), ("equip_AssaultDrive", 50000)];
        yield return ("CharaInitParam", Make("CharaInitParam",
            (800, "No design", [.. equipment, ("assemDataID", 800)]),
            (1000, "Old design", [.. equipment, ("assemDataID", 1000)]),
            (1100, "Not linked", [.. equipment, ("assemDataID", 0)]),
            (1200, "Raven", [.. equipment, ("assemDataID", 1200)]),
            (1300, "Damaged design", [.. equipment, ("assemDataID", 1300)]),
            (1499, null, [.. equipment, ("assemDataID", -1)]),
            (1500, "Taken", [("equip_Helm", 0x0FFFFFFF), ("assemDataID", -1)])));
        yield return ("EquipParamWeapon", Make("EquipParamWeapon", (10000, "Rifle", []), (20000, "Blade", []), (30000, "Launcher", []), (40000, null, []),
            (50000, "Assault Armor", []), (299100, "Loader (R)", []), (299300, "Loader (L)", [])));
        yield return ("EquipParamProtector", Make("EquipParamProtector", (1000, "Head", []), (2000, "Core", []), (3000, "Arms", []), (4000, "Legs", [])));
        yield return ("EquipParamBooster", Make("EquipParamBooster", (100, "Booster", [])));
        yield return ("EquipParamGenerator", Make("EquipParamGenerator", (200, "Generator", [])));
        yield return ("EquipParamFcs", Make("EquipParamFcs", (300, "FCS", [])));
    }

    /// <summary>The tool, without an interface.</summary>
    private sealed class Tool
    {
        private readonly object tool = RuntimeHelpers.GetUninitializedObject(typeof(ParamAcAssemblyTool));
        public readonly AcDesignBank Bank;
        public readonly ActionManager Actions = new();

        public Tool(ProjectEntry project)
        {
            Bank = new AcDesignBank(project);
            var editor = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
            typeof(ParamEditorScreen).GetField("_acDesigns", Hidden).SetValue(editor, Bank);
            editor.ActionManager = Actions;
            var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
            view.Editor = editor;
            typeof(ParamAcAssemblyTool).GetField("View", Hidden).SetValue(tool, view);
        }

        public object Call(string method, params object[] arguments) =>
            typeof(ParamAcAssemblyTool).GetMethod(method, Hidden).Invoke(tool, arguments);

        public void Edit(int design, Action<AcDesign> change) => Call("Edit", design, "", change);
    }

    private static object Edit(string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = ProjectType.AC6, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        var tool = new Tool(entry);
        var bank = tool.Bank;
        if (!bank.EnsureLoaded())
            throw new Exception(bank.LoadError);
        var rows = Params().First().Param.Rows;
        Param.Row RowOf(int id) => rows.First(r => r.ID == id);

        var designs = bank.DesignIds.Select(id =>
        {
            bank.GetDesign(id, out var error);
            return new { Id = id, Name = bank.GetEntryName(id), Label = tool.Call("DescribeDesign", id), Error = error };
        }).ToArray();
        var suggested = rows.ToDictionary(r => r.ID.ToString(), r => tool.Call("SuggestDesignId", r.ID));

        var steps = new List<object>();
        void Step(string command, object arguments, int design, Action change)
        {
            var before = bank.Version;
            change();
            steps.Add(new { Command = command, Arguments = arguments, Design = design, IsStep = bank.Version != before, File = Convert.ToBase64String(bank.GetBytes(design)) });
        }
        void Name(int design, string section, string text) =>
            Step("rename", new { design, name = section, text }, design, () => tool.Edit(design, d => d.SetString(section, text)));
        void Part(int design, int slot, int value) => Step("part", new { design, slot, value = $"{value}" }, design, () => tool.Edit(design, d =>
        {
            if (AcAssemblySlot.Known.FirstOrDefault(s => s.Index == slot) is { } known)
                d.SetSlotId(known, value);
            else
                d.SetRawSlot(slot, value);
        }));
        void Color(int design, int record, int color, params int[] value) => Step("color", new { design, record, color, value, live = false }, design, () =>
            tool.Edit(design, d => d.SetColor(record, color < 6 ? color : color - 6, new Vector4(value[0], value[1], value[2], value[3]) / 255f, color >= 6)));
        void Create(int row, int template, int id) => Step("create", new { row, template, id = $"{id}" }, id, () =>
        {
            var copy = AcDesign.Read(bank.GetBytes(template));
            tool.Call("FillFromRow", RowOf(row), copy);
            tool.Call("Execute", new AcDesignEditAction(bank, id, null, copy.Write(), ""));
        });

        Name(1200, "AcName", "STEEL HAZE オルトゥス");
        Name(1200, "DataName", "");
        Name(1200, "DataName", "");
        Name(1000, "AcName", "Uncompressed");
        // An older design doesn't have it
        Name(1000, "DataName", "Nothing");
        Part(1200, 9, 30000);
        Part(1200, 0, 3000);
        Part(1200, 4, 0);
        Part(1200, 6, -7);
        Part(1200, 5, 0x0FFFFFFF);
        Part(1200, 2, 7);
        Part(1200, 2, 7);
        Part(1200, 7, -2);
        Part(1200, 17, int.MaxValue);
        Color(1200, 0, 0, 1, 2, 3, 4);
        Color(1200, 13, 9, 255, 128, 127, 0);
        Color(1000, 5, 6, 10, 20, 30, 40);
        Step("copy-record", new { design = 1200, record = 13 }, 1200, () => tool.Edit(1200, d =>
        {
            for (var r = 0; r < AcDesign.ColoringRecordCount; r++)
                if (r != 13)
                    d.CopyColoringRecord(13, r);
        }));
        Step("fill", new { design = 1000, row = 1100 }, 1000, () => tool.Edit(1000, d => tool.Call("FillFromRow", RowOf(1100), d)));
        Create(800, 1200, 800);
        Create(1100, 1000, 1100);
        Create(1500, 9990004, 20000000);
        Name(1100, "AcName", "New");

        if (!bank.Save())
            throw new Exception("The binder wasn't saved");
        var saved = BND4.Read(File.ReadAllBytes(Path.Join(temp, "project", BinderPath)));
        return new
        {
            Designs = designs,
            Suggested = suggested,
            Steps = steps,
            Compression = saved.Compression.ToString(),
            // What the entries hold is in the steps
            Saved = saved.Files.Select(f => $"{f.ID} {(int)f.Flags} {f.Name} {f.Bytes.Length > 0}").ToArray()
        };
    }

    #endregion
}
