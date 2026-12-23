using System.Buffers.Binary;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The game file check: cutscenes (MQB), and the archives they are in.</summary>
public sealed class GameReadCutscene : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    private const string Scene = "s10.mqb";

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "cutscene");
        var scene = new Cutscene();
        var path = group.File("scene.mqb", scene.Data);
        Heads(group, path);
        Records(group, path, scene);
        Animations(group, path, scene);
        Placements(group, path, scene);
        Timelines(group, path, scene);
        Archives(group);

        group.Fuzz<CutsceneGameReader>(Game.ER, Scene, path, 45);
        group.Fuzz<CutsceneGameReader>(Game.NR, Scene, path, 25);
        group.Fuzz<CutsceneGameReader>(Game.ER, Scene, "sb-scripts/mqb/DarkSouls3_le.bin", 25);
        group.Fuzz<CutsceneGameReader>(Game.NR, Scene, "sb-scripts/mqb/Nightreign_le.bin", 25);
        group.Fuzz<CutsceneGameReader>(Game.DS3, Scene, "sb-scripts/mqb/DarkSouls3_timelines.bin", 25);
        group.Save();
    }

    private static void Put(byte[] d, int at, params int[] values)
    {
        foreach (var (i, value) in values.Index()) BinaryPrimitives.WriteInt32LittleEndian(d.AsSpan(at + i * 4), value);
    }
    private static void Put(byte[] d, int at, float value) => BinaryPrimitives.WriteSingleLittleEndian(d.AsSpan(at), value);
    private static void Fill(byte[] d, int at, char letter, int count)
    {
        for (var i = 0; i < count; i++) BinaryPrimitives.WriteUInt16LittleEndian(d.AsSpan(at + i * 2), letter);
    }

    /// <summary>Two cuts and three resources. Everything has a place in it that the cases know.</summary>
    private sealed class Cutscene
    {
        private readonly List<byte> _data = [];

        public byte[] Data { get; }
        public int Own, Resource, Cut, Text, Number, Sequence, Keys, Event, OtherEvent, Placement, Timeline, List, Paths;

        /// <param name="names">The paths of the first resources, after N:\data\</param>
        public Cutscene(params string[] names)
        {
            if (names.Length == 0) names = ["s10_00_0000\\cut0010\\a0000.hkt", "s10_00_0000\\cut0010\\a0001.hkt"];
            Add("MQB "u8); Add(0, 0xCA, 0x24, 0, 1); Add(new byte[0xC]);
            Name("s10_00_0000"); Add(0, 3, 2, 1, 0, 0, 0, 0);
            Own = Parameter("Own", 6, 5);

            // One cut has a file for each of the first two, and nothing names the last one
            Resource = Name("model"); Add(0, 0, 0, 1);
            Parameter("", 1, 1);
            Name(""); Add(0, 0, 0, 0);
            Name("sound"); Add(0, 0, 0, 0);

            Cut = Name("cut0010"); Add(2, 0, 0, 2, 2, 0, 0, 0);
            Text = Parameter("Text", 10, 12); Add(Encoding.Unicode.GetBytes("Hello\0"));
            Number = Parameter("Number", 8, 0);

            Event = _data.Count; Add(0, 0, 0, 0, 0, 0, 0, 0, 0, 1, -1, 0);
            Parameter("Of the event", 12, 3); Add("abc"u8);
            Placement = _data.Count; Add(0, 3, 1, 1, 1, 1, 0, 0);
            for (var i = 0; i < 3; i++) { Add(BitConverter.GetBytes(i * 10f)); Add(new byte[0x6C]); }
            Add(new byte[0x10 + 0x28 + 0x28 + 0x70]);
            OtherEvent = _data.Count; Add(0, 1, 1, 0, 0, 0, 30, 0, 1, 0, 0, 0);
            Add(0, 0, 0, 0, 0, 0, 0, 0);

            Name(""); Add(0, 0, 0, 0, 0, 0, 0, 0);

            Timeline = _data.Count; Add(new byte[0x28]);
            List = _data.Count; Add(Event, OtherEvent);
            var own = Parameter("Of the timeline", 3, 1);
            Sequence = _data.Count; Add(0x1C, 3, 7, 0, 0x10, Sequence + 0x1C, Number + 0x48);
            Keys = _data.Count;
            for (var i = 0; i < 3; i++) Add(0, 0, i * 10, 0);
            Paths = _data.Count; Add(new int[Math.Max(3, names.Length)]);
            Add(Encoding.Unicode.GetBytes("N:\\data\0"));
            var paths = new List<int>();
            foreach (var name in names)
            {
                paths.Add(_data.Count);
                Add(Encoding.Unicode.GetBytes($"N:\\data\\{name}\0"));
            }

            Data = [.. _data];
            Put(Data, 0x10, Paths);
            Put(Data, 0x24 + 0x44, Math.Max(3, names.Length));
            Put(Data, Paths, [.. paths]);
            Put(Data, Cut + 0x54, Timeline);
            Put(Data, Number + 0x50, Sequence, 1);
            Put(Data, Timeline, List, 1, own, 1, -1);
            Put(Data, Timeline + 0x14, List + 4, 1, 0, 0, 0);
        }

        private void Add(ReadOnlySpan<byte> bytes) => _data.AddRange(bytes);
        private void Add(params int[] values) { foreach (var v in values) _data.AddRange(BitConverter.GetBytes(v)); }

        private int Name(string name)
        {
            var at = _data.Count;
            Add(Encoding.Unicode.GetBytes(name.PadRight(32, '\0')));
            return at;
        }

        private int Parameter(string name, int type, int value)
        {
            var at = Name(name);
            Add(type, 0, value, 0, 0, 0, 0, 0);
            return at;
        }
    }

    private static void Heads(GameReadFixtures group, string path)
    {
        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3, Game.DS2S, Game.DS1R })
        {
            void Add(string name, Action<byte[]> edit = null) => group.Add<CutsceneGameReader>(name, game, Scene, path, edit ?? (_ => { }));
            Add("a cutscene");
            if (game is Game.DS2S) Add("another file, which is not looked at", d => d[0] = 0);
            else if (game != Game.DS1R) Add("names of kind 2", d => d[5] = 2);
        }
        foreach (var game in new[] { Game.ER, Game.NR })
        {
            void Add(string name, Action<byte[]> edit) => group.Add<CutsceneGameReader>(name, game, Scene, path, edit);
            Add("names of kind 1", d => d[5] = 1);
            Add("names of kind 3", d => d[5] = 3);
            Add("names that say they are another kind", d => d[0x21] = 1);
        }

        void Er(string name, Action<byte[]> edit) => group.Add<CutsceneGameReader>(name, Game.ER, Scene, path, edit);
        Er("an older version", d => Put(d, 8, 0xC8));
        Er("the first version that is known", d => Put(d, 8, 0xC9));
        foreach (var name in new[] { "s10.MQB", "mqb", "s10.mqb.bak" }) group.Add<CutsceneGameReader>($"saved as {name}", Game.ER, name, path);
        group.Add<CutsceneGameReader>("shorter than its header", Game.ER, Scene, path, d => d[..0x83]);
        Er("another file", d => d[3] = 0);
        Er("a console file", d => d[4] = 0xFF);
        Er("64-bit offsets", d => d[6] = 0xFF);
        Er("another size of the header", d => Put(d, 0xC, 0x28));
        Er("no 1 in the header", d => Put(d, 0x14, -1));
    }

    private static void Records(GameReadFixtures group, string path, Cutscene s)
    {
        void Add(string name, Action<byte[]> edit) => group.Add<CutsceneGameReader>(name, Game.ER, Scene, path, edit);
        void Cut(string name, int length) => group.Add<CutsceneGameReader>($"cut off in {name}", Game.ER, Scene, path, d => d[..length]);
        Cut("its parameters", s.Own + 0x5F);
        Cut("a resource", s.Resource + 0x4F);
        Cut("a cut", s.Cut + 0x5F);
        Cut("an event", s.Event + 0x2F);
        Cut("a parameter of an event", s.Event + 0x40);
        Cut("a placement", s.Placement + 0x1F);
        Cut("the keys of a placement", s.Placement + 0x100);
        Cut("the timelines", s.Timeline + 0x27);
        Cut("the events of a timeline", s.List + 4);
        Cut("the text after the paths", s.Paths + 0x10);
        Cut("a path", s.Data.Length - 2);

        Add("too many parameters", d => Put(d, 0x24 + 0x4C, -1));
        Add("too many resources", d => Put(d, 0x24 + 0x44, -1));
        Add("too many cuts", d => Put(d, 0x24 + 0x48, -1));
        Add("a parameter with a negative length", d => Put(d, s.Text + 0x48, -1));
        Add("a parameter with a length past the end", d => Put(d, s.Text + 0x48, int.MaxValue));
        foreach (var type in new[] { 9, 19, 20 }) Add($"a length of -1 in type {type}", d => { Put(d, s.Number + 0x40, type); Put(d, s.Number + 0x48, -1); });

        Add("a name of 31 characters", d => Fill(d, s.Cut, '長', 31));
        Add("names of 32 characters", d => { foreach (var at in new[] { s.Resource, s.Cut, s.Text }) Fill(d, at, '長', 32); });
        Add("names without a meaning", d => { Fill(d, s.Cut, '\uD800', 2); Fill(d, s.Text, '長', 3); Put(d, s.Text + 0x48, 0); });
        Add("a text without an end", d => Fill(d, s.Text + 0x60 + 10, 'x', 1));
        Add("a text without room for its end", d => { Put(d, s.Text + 0x48, 1); Put(d, 0x24 + 0x48, 0); });

        foreach (var resource in new[] { 3, -1 }) Add($"resource {resource}, which is not there", d => Put(d, s.Event + 4, resource));
        Add("a timeline that is not there", d => Put(d, s.Event + 8, 2));
        Add("a negative timeline", d => Put(d, s.Event + 8, -2));
        foreach (var parent in new[] { -2, 2 }) Add($"an event under timeline {parent}, which is not there", d => Put(d, s.Event + 0x28, parent));
        Add("an event on no timeline", d => Put(d, s.Event + 8, -1));
        Add("nothing to repeat", d => Put(d, s.OtherEvent + 0x18, 0));

        Add("no list of paths", d => Put(d, 0x10, -1));
        Add("a path that is not in the file", d => Put(d, s.Paths, s.Data.Length));
        Add("a negative path", d => Put(d, s.Paths + 8, int.MinValue));
        Add("no paths", d => Put(d, s.Paths, 0, 0));
    }

    private static void Animations(GameReadFixtures group, string path, Cutscene s)
    {
        void Add(string name, Action<byte[]> edit) => group.Add<CutsceneGameReader>(name, Game.ER, Scene, path, edit);
        Add("an animation past the end", d => Put(d, s.Number + 0x50, s.Data.Length - 0x1B));
        Add("an animation at a negative offset", d => Put(d, s.Number + 0x50, -1));
        Add("an animation of another size", d => Put(d, s.Sequence, 0x20));
        Add("no animation at an offset", d => Put(d, s.Number + 0x54, 0));
        Add("two animations", d => Put(d, s.Number + 0x54, 2));
        Add("as many keys as can be", d => { Put(d, s.Sequence + 4, -1); Put(d, s.Sequence + 0x10, -1); });
        Add("a key that is too small", d => { Put(d, s.Sequence + 4, 1); Put(d, s.Sequence + 0x10, 0xF); });
        Add("no keys, of no size", d => { Put(d, s.Sequence + 4, 0); Put(d, s.Sequence + 0x10, 0); });
        Add("curves with keys that are too small", d => { d[s.Sequence + 0xC] = 2; Put(d, s.Sequence + 0x10, 0x17); });
        Add("curves", d => { d[s.Sequence + 0xC] = 2; Put(d, s.Sequence + 0x10, 0x18); Put(d, s.Sequence + 4, 2); Put(d, s.Keys + 0x20, 1); });
        Add("an unknown curve", d => d[s.Sequence + 0xC] = 3);
        foreach (var type in new[] { 1, 4, 6, 10 }) Add($"values of type {type}", d => Put(d, s.Sequence + 8, type));
        Add("a value outside the file", d => Put(d, s.Sequence + 0x18, s.Data.Length - 3));
        Add("a value at a negative offset", d => Put(d, s.Sequence + 0x18, -1));
        Add("a value of something in front", d => Put(d, s.Sequence + 0x18, s.Number + 0x44));
        Add("a value of something behind", d => Put(d, s.Sequence + 0x18, s.Number + 0x5D));
        Add("the end of the own value", d => Put(d, s.Sequence + 0x18, s.Number + 0x5C));
        foreach (var (type, size) in new[] { (3, 1), (5, 2), (9, 8) })
        {
            Add($"the last value of type {type} that fits", d => { Put(d, s.Sequence + 8, type); Put(d, s.Sequence + 0x18, s.Number + 0x60 - size); });
            Add($"the first value of type {type} that does not fit", d => { Put(d, s.Sequence + 8, type); Put(d, s.Sequence + 0x18, s.Number + 0x61 - size); });
        }
        Add("keys that are not in order", d => { Put(d, s.Keys + 8, 25); Put(d, s.Keys + 0x28, -1); });
        Add("a key after a step back", d => { Put(d, s.Keys + 8, 25); Put(d, s.Keys + 0x28, 15); });
    }

    private static void Placements(GameReadFixtures group, string path, Cutscene s)
    {
        void Add(string name, Action<byte[]> edit) => group.Add<CutsceneGameReader>(name, Game.ER, Scene, path, edit);
        int Key(int i) => s.Placement + 0x20 + i * 0x70;
        Add("a placement of another kind", d => Put(d, s.Placement, 0xABC));
        foreach (var field in new[] { 4, 0x14 }) Add($"far too many at 0x{field:X} of a placement", d => Put(d, s.Placement + field, -1));
        Add("a placement that is not a number", d => { Put(d, Key(1) + 0x10, float.NaN); Put(d, Key(2) + 0x6C, float.PositiveInfinity); });
        Add("keys that go back", d => { Put(d, Key(1), 1234.5678f); Put(d, Key(2), -0.125f); });
        Add("keys that go back without end", d => Put(d, Key(1), float.NegativeInfinity));
        Add("a key after a step back", d => { Put(d, Key(0), 30f); Put(d, Key(1), 15f); });
        Add("a key at no time", d => Put(d, Key(1), float.NaN));
        Add("two keys at the same time", d => Put(d, Key(1), 0f));
    }

    private static void Timelines(GameReadFixtures group, string path, Cutscene s)
    {
        void Add(string name, Action<byte[]> edit) => group.Add<CutsceneGameReader>(name, Game.ER, Scene, path, edit);
        Add("timelines at a negative offset", d => Put(d, s.Cut + 0x54, -1));
        Add("a timeline under one that is not there", d => Put(d, s.Timeline + 0x10, 2));
        Add("a timeline under itself", d => Put(d, s.Timeline + 0x10, 0));
        Add("the last timeline under itself", d => Put(d, s.Timeline + 0x24, 1));
        Add("two timelines under each other", d => Put(d, s.Timeline + 0x10, 1));
        Add("a timeline under one that is under itself", d => { Put(d, s.Timeline + 0x10, 1); Put(d, s.Timeline + 0x24, 1); });
        Add("a list of events outside the file", d => Put(d, s.Timeline, -4));
        Add("too many events in a timeline", d => Put(d, s.Timeline + 4, -1));
        Add("something else than an event in a timeline", d => { Put(d, s.List, s.Placement); Put(d, s.List + 4, s.Placement); });
        Add("an event of another timeline", d => Put(d, s.List, s.OtherEvent));
        Add("parameters of a timeline outside the file", d => Put(d, s.Timeline + 8, -1));
    }

    private static void Archives(GameReadFixtures group)
    {
        const string scene = "s10_00_0000.cutscenebnd";
        const int first = 0x40, last = 0x64, cutscene = 0x88, id = 0x1C, name = 0x20;

        byte[] Archive(byte[] mqb) => new BND4
        {
            Version = "07D7R6", Unicode = true, Format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression,
            Files = [File(100_000, "a0000.hkx", [1]), File(100_001, "a0001.hkx", [2]), File(100_000_000, Scene, mqb)],
        }.Write();
        static BinderFile File(int id, string name, byte[] data) => new(Binder.FileFlags.Flag1, id, $@"N:\GR\data\{name}", data);

        var path = group.File("scene.cutscenebnd", Archive(new Cutscene().Data));
        void Add(string what, Action<byte[]> edit = null, string saveAs = scene, Game game = Game.ER) => group.Add<Bnd4GameReader>(what, game, saveAs, path, edit ?? (_ => { }));
        void Paths(string what, params string[] paths) => group.Add<Bnd4GameReader>(what, Game.ER, scene, path, _ => Archive(new Cutscene(paths).Data));

        foreach (var game in new[] { Game.ER, Game.NR, Game.DS3, Game.DS2S }) Add("an archive without its last animation", d => Put(d, last + id, 100_002), game: game);
        Add("an archive");
        Add("an archive of the older kind", d => Put(d, last + id, 100_002), "S10_00_0000.REMOBND");
        Add("another archive", d => Put(d, last + id, 100_002), "s10_00_0000.objbnd");
        Add("the archive of another scene", d => Put(d, last + id, 100_002), "s10_00_0001.cutscenebnd");
        Add("two IDs that are not used", d => { Put(d, first + id, 100_000_000); Put(d, last + id, -1); });
        Add("a cutscene with the ID of an animation", d => Put(d, cutscene + id, 99_999_999));
        Add("a cutscene without a name", d => Put(d, cutscene + name, 0));
        Add("a cutscene outside the archive", d => Put(d, cutscene + 0x18, d.Length - 1));
        int In(byte[] d, int at) => BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(cutscene + 0x18)) + at;
        group.Add<Bnd4GameReader>("a cutscene that is too short, with a path", Game.ER, "x.cutscenebnd", path, d =>
        {
            Put(d, cutscene + 8, 0x83);
            Put(d, In(d, 0x10), 0x20);
            Put(d, In(d, 0x20), 0x30);
            Encoding.Unicode.GetBytes("/x/cut1/a1.hkt\0").CopyTo(d, In(d, 0x30));
            Put(d, In(d, 0x24 + 0x44), 1);
        });
        Add("more paths than fit", d =>
        {
            var length = BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(cutscene + 8));
            Put(d, In(d, 0x24 + 0x44), (length - BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(In(d, 0x10)))) / 4 + 1);
            Put(d, last + id, 100_002);
        });
        Add("an archive without IDs", d => { d[0x31] &= 0xBF; foreach (var entry in new[] { first, last, cutscene }) Put(d, entry + id, BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(entry + name))); });

        var paths = group.File("paths.cutscenebnd", Archive(new Cutscene(
            "S10_00_0000/CUT10/x/y\\A7.HKT", "s10_00_0000\\cut9999\\a9999.hkt", "x\\cut0001\\s10_00_0000\\cut0010\\a0002.hkt", "s10_00_0000\\cut0010\\x\\cut0001\\a0003.hkt",
            "s10_00_0000\\cut0010\\a0004.h\u212At", "s10_00_0000\\cut0010\\a0005.hkt\n",
            // Not the Havok file of a cut
            "s10_00_0000\\cut00100\\a0006.hkt", "s10_00_0000\\cut0010\\b0006.hkt", "s10_00_0000\\cut0010\\a0006.hkx", "s10_00_0000\\cut0010\\a00006.hkt").Data));
        group.Add<Bnd4GameReader>("all kinds of paths", Game.ER, scene, paths);
        Paths("a number in other digits", "s10_00_0000\\cut0010\\a\u0661.hkt");
        Paths("a number in other digits of another scene", "s10_00_0001\\cut0010\\a\u0661.hkt");
        Paths("a number in digits over U+FFFF", "s10_00_0000\\cut0010\\a\U0001D7D8.hkt");

        group.Fuzz<Bnd4GameReader>(Game.ER, scene, path, 45);
    }
}
