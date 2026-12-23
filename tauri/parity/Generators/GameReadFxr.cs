using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;
using Function = SoulsFormats.FxrPropertyFunction;

namespace Smithbox.Parity;

/// <summary>The game file check: effects from Dark Souls III on, and the archives they are in.</summary>
public sealed class GameReadFxr : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    // The lists in the header
    private const int StateLists = 0, States = 1, Conditions = 2, Nodes = 3, Configs = 4, Actions = 5, Properties = 6, Modifiers = 7, ModifierProperties = 8, Blocks = 9, Values = 10;
    private static readonly int[] Sizes = [0x10, 0x10, 0x60, 0x30, 0x20, 0x40, 0x28, 0x20, 0x18, 0x10, 4];

    private static readonly (Game Game, FxrGame Own, FxrRules Rules)[] Games =
    [
        (Game.ER, FxrGame.ER, FxrRules.ER), (Game.NR, FxrGame.NR, FxrRules.NR), (Game.AC6, FxrGame.AC6, FxrRules.AC6), (Game.SDT, FxrGame.SDT, FxrRules.SDT),
        (Game.DS3, FxrGame.DS3, FxrRules.DS3),
    ];

    private GameReadFixtures _group;

    public void Generate(Fixtures fixtures)
    {
        fixtures.Json("fxr_rules.json", Games.Select(g => new object[]
        {
            g.Game.ToString(), g.Rules.Version, g.Rules.Table, g.Rules.ModifierKinds, g.Rules.SplitCurves, g.Rules.ResourceLists,
        }));

        _group = new GameReadFixtures(fixtures, "fxr");
        string File(FxrGame game) => _group.File($"{game}.fxr", Effect(game).Write());
        var (er, nr, ds3) = (File(FxrGame.ER), File(FxrGame.NR), File(FxrGame.DS3));
        // The games in between take the same files
        Dictionary<Game, string> files = new() { [Game.ER] = er, [Game.SDT] = er, [Game.NR] = nr, [Game.AC6] = nr, [Game.DS3] = ds3 };

        foreach (var (game, own, _) in Games) EachGame(game, own, files[game]);
        _group.Add<FxrGameReader>("a game without these files", Game.DS2S, "f000000001.fxr", er, _ => { });
        Header(er, ds3);
        Names(er);
        Parts(er);
        Curves(nr);
        Tree(er);
        StateConditions(er);
        Archives();

        foreach (var (game, own, _) in Games)
        {
            _group.Fuzz<FxrGameReader>(game, "f000000001.fxr", files[game], 70);
            _group.Fuzz<FxrGameReader>(game, "f000000001.fxr", $"sb-fx/fxr3/rich_{own}.fxr", 15);
        }
        _group.Save();
    }

    #region An effect

    private static FxrProperty Property(Function function, int channels, int keys, int modifier = 0, int fields = 1, bool loop = false)
    {
        var values = Enumerable.Range(1, channels).Select(i => i / 4f).ToArray();
        List<FxrKeyframe> Keys(int count, float[] value) =>
            Enumerable.Range(0, count).Select(i => new FxrKeyframe { Position = i, Value = value, In = value, Out = value }).ToList();

        var property = new FxrProperty();
        new FxrCurve
        {
            Function = function, ValueType = (FxrValueType)(channels - 1), Loop = loop, Constant = values, Keyframes = Keys(keys, values),
            ComponentKeyframes = Enumerable.Range(0, channels).Select(i => Keys(keys + i, [1])).ToArray(),
        }.EncodeInto(property);
        if (modifier != 0)
            property.Modifiers.Add(new FxrModifier
            {
                TypeEnumA = (ushort)(modifier << 4 | channels - 1), Fields = Enumerable.Repeat(1u, fields).ToList(),
                Properties = modifier >> 4 == 0xE0 ? [new FxrProperty { Function = Function.One }] : [],
            });
        return property;
    }

    private static FxrAction Action(int type, int values, params FxrProperty[] properties) =>
        new() { Type = (short)type, Fields1 = Enumerable.Range(0, values).Select(i => (uint)i).ToList(), Properties1 = [.. properties] };

    private static FxrNode Node(int type, FxrAction action, params FxrNode[] children) =>
        new() { Type = (short)type, Actions = [action], Children = [.. children] };

    /// <summary>One of everything that the game takes.</summary>
    private static FXR Effect(FxrGame game)
    {
        var file = FXR.Create(game, 1);
        FxrStateCondition Condition(short left, short right) => new()
        {
            Left = new FxrOperand { Type = left, HasValue = left is -4 or -3, RawValue = 5 }, Right = new FxrOperand { Type = right, HasValue = right is -4 or -3, RawValue = 6 },
        };
        file.States = [new() { Conditions = { Condition(-1, -4), Condition(-3, -2) } }, new()];

        FxrAction StateMap(params int[] configs) => new() { Type = 133, Section10s = [[.. configs]] };
        var kinds = game switch { FxrGame.DS3 => 0xE06, _ => 0xE07 };
        var shown = Node(2200, StateMap(0, 1), Node(2001, Action(132, 1)));
        shown.Configs =
        [
            new() { Actions = { Action(35, 6), Action(600, 5, Enumerable.Range(0, 6).Select(i => Property((Function)i, i % 4 + 1, 2)).ToArray()) } },
            new()
            {
                Actions =
                {
                    Action(1, 3, Property(Function.Hermite, 1, 3, 0xD05, 2), Property(Function.Linear, 2, 1, 0xF05, 4, true), Property(Function.Zero, 3, 0, 0xE06), Property(Function.Constant, 4, 0, kinds)),
                    new() { Type = 5000, Fields2 = { 1, 2 }, Properties2 = { Property(Function.Stepped, 1, 1) } },
                },
            },
        ];
        if (game is FxrGame.NR or FxrGame.AC6) shown.Configs[0].Actions[1].Properties1[0] = Property(Function.ComponentHermite, 3, 1, 0xD08, 9);
        file.Root.Actions = [Action(199, 0)];
        file.Root.Children = [shown, Node(2202, StateMap(-1, -1)), Node(2002, StateMap(-1, -1), Node(2200, StateMap(-1, -1)))];
        file.RebuildReferences();
        return file;
    }

    /// <summary>An effect with two versions. Each has a list of states and a first node of its own, with one node below that.</summary>
    private static byte[] TwoVersions()
    {
        var file = FXR.Create(FxrGame.ER, 1);
        file.Root.Children = [Node(2000, Action(199, 0))];
        file.RebuildReferences();
        var one = file.Write();
        int lists = one.Length + 15 & ~15, nodes = lists + 2 * Sizes[StateLists];
        var d = new byte[nodes + 4 * Sizes[Nodes]];
        one.CopyTo(d, 0);
        for (var version = 0; version < 2; version++)
        {
            one.AsSpan(At(one, StateLists), Sizes[StateLists]).CopyTo(d.AsSpan(lists + version * Sizes[StateLists]));
            for (var node = 0; node < 2; node++)
                one.AsSpan(At(one, Nodes, node), Sizes[Nodes]).CopyTo(d.AsSpan(nodes + (version + 2 * node) * Sizes[Nodes]));
            I64(d, nodes + version * Sizes[Nodes] + 0x28, nodes + (version + 2) * Sizes[Nodes]);
        }
        foreach (var (list, at, count) in new[] { (StateLists, lists, 2), (Nodes, nodes, 4) }) { I32(d, 0x10 + 8 * list, (uint)at); I32(d, 0x14 + 8 * list, (uint)count); }
        I32(d, 0x68, 2);
        return d;
    }

    #endregion

    private static uint U32(byte[] d, int at) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(at));
    private static void I16(byte[] d, int at, int value) => BinaryPrimitives.WriteUInt16LittleEndian(d.AsSpan(at), (ushort)value);
    private static void I32(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at), value);
    private static void I64(byte[] d, int at, long value) => BinaryPrimitives.WriteInt64LittleEndian(d.AsSpan(at), value);

    /// <summary>Where a record of a list is.</summary>
    private static int At(byte[] d, int list, int index = 0) => (int)U32(d, 0x10 + 8 * list) + Sizes[list] * index;

    /// <summary>The record with this type.</summary>
    private static int Typed(byte[] d, int list, int type) =>
        Enumerable.Range(0, (int)U32(d, 0x14 + 8 * list)).Select(i => At(d, list, i)).First(at => BinaryPrimitives.ReadUInt16LittleEndian(d.AsSpan(at)) == type);

    private void EachGame(Game game, FxrGame own, string path)
    {
        void Add(string what, Action<byte[]> edit) => _group.Add<FxrGameReader>(what, game, "f000000001.fxr", path, edit);
        Add("nothing wrong", _ => { });
        if (game is Game.ER or Game.DS3) Add("the version of other games", d => d[6] = (byte)(game == Game.DS3 ? 5 : 4));
        Add("an action with too few values", d => I16(d, Typed(d, Actions, 600), 607));
        Add("a curve with keys for each channel", d => I16(d, At(d, Properties), 0x70));
        Add("the newest modifier", d => I16(d, At(d, Modifiers), 0xD080));
        Add("another modifier", d => I16(d, At(d, Modifiers), 0xE070));
        if (game is Game.ER or Game.DS3) _group.Add<FxrGameReader>("an effect with nothing in it", game, "f1.fxr", $"sb-fx/fxr3/empty_{own}.fxr", _ => { });
    }

    private void Header(string path, string ds3)
    {
        void Add(string what, Action<byte[]> edit) => _group.Add<FxrGameReader>(what, Game.ER, "f000000001.fxr", path, edit);
        _group.Add<FxrGameReader>("another file", Game.ER, "f000000001.ffx", path, _ => { });
        _group.Add<FxrGameReader>("shorter than its header", Game.ER, "F000000001.FXR", path, d => d[..0x87]);
        _group.Add<FxrGameReader>("shorter than its header", Game.DS3, "f000000001.fxr", ds3, d => d[..0x6F]);
        _group.Add<FxrGameReader>("only a header", Game.DS3, "f000000001.fxr", ds3, d => d[..0x70]);
        Add("another start", d => d[2] = 0);
        Add("another kind of file", d => d[8] = 0);
        for (var list = 0; list < Sizes.Length; list++)
        {
            var at = 0x14 + 8 * list;
            Add($"more records than fit in list {list}", d => I32(d, at, uint.MaxValue));
        }
        Add("the last lists are cut off", d => { I32(d, 0x74, 0x10000); I32(d, 0x78, uint.MaxValue); I32(d, 0x84, 0x10000); });
        _group.Add<FxrGameReader>("no last lists", Game.DS3, "f000000001.fxr", ds3, d => { I32(d, 0x74, 0x10000); I32(d, 0x7C, 0x10000); });

        Add("more versions of the effect than there are", d => I32(d, 0x68, 2));
        var two = _group.File("two_versions.fxr", TwoVersions());
        _group.Add<FxrGameReader>("two versions of the effect", Game.ER, "f1.fxr", two, _ => { });
        _group.Add<FxrGameReader>("a second version without states and with another first node", Game.ER, "f1.fxr", two,
            d => { I32(d, At(d, StateLists, 1) + 4, 0); I16(d, At(d, Nodes, 1), 2200); });
        _group.Add<FxrGameReader>("two versions of the effect that share a node", Game.ER, "f1.fxr", two, d => I64(d, At(d, Nodes, 1) + 0x28, At(d, Nodes, 2)));
        Add("no nodes", d => { I32(d, 0x14 + 8 * Nodes, 0); });
    }

    private void Names(string path)
    {
        void Add(string saveAs, uint id) => _group.Add<FxrGameReader>($"{saveAs} with the ID {(int)id}", Game.ER, saveAs, path, d => I32(d, 0xC, id));
        Add("f000000002.fxr", 1);
        Add("F1.x.fxr", 2);
        Add("f2000.fxr", 2000);
        Add("f3000.fxr", 3000);
        Add("sfx.fxr", 0);
        Add("sfx.fxr", 2999);
        Add("f+5.fxr", 1);
        Add("f2147483648.fxr", 1);
        Add("s5.fxr", 1);
        Add(@"sfx\f7.fxr", 7);
    }

    /// <summary>What a record says of its own part of another list.</summary>
    private void Parts(string path)
    {
        void Add(string what, Action<byte[]> edit) => _group.Add<FxrGameReader>(what, Game.ER, "f000000001.fxr", path, edit);
        foreach (var (list, offset, count, what) in new[]
                 {
                     (StateLists, 8, 4, "states"), (Properties, 0x10, 8, "values of a property"), (Properties, 0x18, 0x20, "modifiers"), (Modifiers, 0x10, 8, "values of a modifier"),
                     (Modifiers, 0x18, 0xC, "properties of a modifier"), (ModifierProperties, 0x10, 8, "values of a modifier's property"), (Nodes, 0x18, 8, "configs"),
                     (Nodes, 0x20, 0xC, "actions"), (Nodes, 0x28, 0x10, "nodes"), (Configs, 0x10, 8, "configs of a config"), (Configs, 0x18, 0xC, "actions of a config"),
                     (Actions, 0x20, 0x14, "values of an action"), (Actions, 0x28, 0x18, "blocks"), (Actions, 0x30, 0x1C, "properties"), (States, 8, 4, "conditions"),
                     (Blocks, 0, 8, "values of a block"),
                 })
            Add($"too many {what}", d => I32(d, At(d, list) + count, 0x10000 + U32(d, At(d, list) + count)));

        Add("states without an offset", d => I64(d, At(d, StateLists) + 8, 0));
        Add("states from the middle of one", d => I64(d, At(d, StateLists) + 8, At(d, States) + 8));
        Add("states before the list", d => I64(d, At(d, StateLists) + 8, At(d, States) - 0x10));
        Add("no states at the end of the list", d => { I64(d, At(d, StateLists) + 8, At(d, States, 2)); I32(d, At(d, StateLists) + 4, 0); });
        Add("states behind the list", d => I64(d, At(d, StateLists) + 8, At(d, States, 1)));
        Add("states that end behind every number", d =>
        {
            var first = At(d, States);
            I64(d, At(d, StateLists) + 8, first + (long.MaxValue - first) / 0x10 * 0x10);
        });
        Add("values of a curve that end behind every number", d =>
        {
            var at = Typed(d, Properties, 0x30);
            I64(d, at + 0x10, At(d, Values) + (long.MaxValue - At(d, Values)) / 4 * 4);
        });

        Add("few values and properties for an unknown action", d => I16(d, Typed(d, Actions, 600), 610));
        Add("too few values of an action", d => I32(d, Typed(d, Actions, 35) + 8, 5));
        Add("too few blocks of an action", d => I16(d, Typed(d, Actions, 600), 201));
        Add("too few properties of an action", d => I32(d, Typed(d, Actions, 600) + 0x10, 5));
        Add("an action without a type", d => I16(d, Typed(d, Actions, 600), 0));
        _group.Add<FxrGameReader>("the game's own mistake", Game.SDT, "f000800043.fxr", path, d => I16(d, Typed(d, Actions, 600), 607));

        Add("a modifier with too many channels", d => I16(d, At(d, Modifiers), 0xD054));
        foreach (var type in new[] { 0xD051, 0xD083, 0xE073 })
            Add($"too few values or properties of modifier {type:X}", d => { I16(d, At(d, Modifiers), type); I32(d, At(d, Modifiers) + 8, 1); I32(d, At(d, Modifiers) + 0xC, 0); });
        Add("no values of a modifier with a property", d => { I16(d, At(d, Modifiers), 0xE060); I32(d, At(d, Modifiers) + 8, 0); });
    }

    private void Curves(string path)
    {
        void Add(string what, int type, Action<byte[], int> edit) =>
            _group.Add<FxrGameReader>(what, Game.NR, "f000000001.fxr", path, d => edit(d, Typed(d, Properties, type)));
        foreach (var type in new[] { 4, 0x1020, 0x2030, 0x80 })
            Add($"type {type:X}", 0x30, (d, at) => I16(d, at, type));

        // Each kind with too few values to have a number of keys, and with another number than it should have
        foreach (var type in new[] { 0x30, 0x40, 0x51, 0x72 })
        {
            Add($"too few values for type {type:X}", type, (d, at) => { I32(d, at + 8, 2); });
            Add($"another number of values than keys for type {type:X}", type, (d, at) => { I32(d, at + 8, U32(d, at + 8) - 1); });
            Add($"very many keys for type {type:X}", type, (d, at) => { I32(d, (int)U32(d, at + 0x10) + (type >> 4 == 7 ? 4 : 0), uint.MaxValue); });
        }
    }

    private void Tree(string path)
    {
        void Add(string what, Action<byte[]> edit) => _group.Add<FxrGameReader>(what, Game.ER, "f000000001.fxr", path, edit);
        int ActionOf(byte[] d, int type) => (int)U32(d, Typed(d, Nodes, type) + 0x20);

        Add("another first node", d => I16(d, At(d, Nodes), 2200));
        Add("a node that is below itself", d => I64(d, Typed(d, Nodes, 2200) + 0x28, At(d, Nodes)));
        Add("a node in two places", d => { I32(d, Typed(d, Nodes, 2202) + 0x10, 1); I64(d, Typed(d, Nodes, 2202) + 0x28, Typed(d, Nodes, 2001)); });
        Add("all nodes below the first two", d =>
        {
            for (var i = 0; i < 2; i++) { I32(d, At(d, Nodes, i) + 0x10, U32(d, 0x14 + 8 * Nodes)); I64(d, At(d, Nodes, i) + 0x28, At(d, Nodes)); }
        });
        Add("a node of an unknown type", d => I16(d, Typed(d, Nodes, 2200), 2201));
        Add("a first node below another", d => I16(d, Typed(d, Nodes, 2202), 2000));
        Add("a reference without an action", d => I32(d, Typed(d, Nodes, 2001) + 0xC, 0));
        Add("a reference without a value", d => I32(d, ActionOf(d, 2001) + 8, 0));
        Add("a node without an action", d => I32(d, Typed(d, Nodes, 2002) + 0xC, 0));
        Add("a node without configs for its states", d => I32(d, ActionOf(d, 2202) + 0xC, 0));
        Add("a node with an empty list of configs for its states", d => I32(d, (int)U32(d, ActionOf(d, 2200) + 0x28) + 8, 0));
        void Map(string what, params uint[] configs) => Add(what, d =>
        {
            var block = (int)U32(d, ActionOf(d, 2200) + 0x28);
            foreach (var (i, config) in configs.Index()) I32(d, (int)U32(d, block) + 4 * i, config);
            I32(d, Typed(d, Nodes, 2200) + 8, 1);
        });
        Map("a config that the node doesn't have", 0, 1);
        Map("configs with numbers no less than the number of states", 2, uint.MaxValue);
    }

    private void StateConditions(string path)
    {
        void Add(string what, Action<byte[]> edit) => _group.Add<FxrGameReader>(what, Game.ER, "f000000001.fxr", path, edit);
        Add("no states", d => { I32(d, At(d, StateLists) + 4, 0); });
        Add("the last known comparison", d => d[At(d, Conditions)] = 11);
        Add("unknown comparisons", d => { d[At(d, Conditions)] = 12; d[At(d, Conditions, 1) + 1] = 1; });
        Add("values at 0", d => { I64(d, At(d, Conditions) + 0x38 + 0x10, 0); I64(d, At(d, Conditions, 1) + 0x10 + 0x10, 0); });
        Add("values outside the file", d => { I64(d, At(d, Conditions) + 0x38 + 0x10, -1); I64(d, At(d, Conditions, 1) + 0x10 + 0x10, d.Length - 3); });
        Add("an unknown kind of value", d => { I16(d, At(d, Conditions) + 0x38, -5); I64(d, At(d, Conditions) + 0x38 + 0x10, 0); });
    }

    private void Archives()
    {
        string File(string name, params string[] files) => _group.File($"{name}.ffxbnd", new BND4
        {
            Version = "07D7R6", Files = files.Select((f, i) => new BinderFile(Binder.FileFlags.Flag1, i, @"N:\GR\data\sfx\" + f, new byte[4])).ToList(),
        }.Write());

        const string name = "sfxbnd_commoneffects.ffxbnd";
        var full = File("full", @"effect\f000000001.fxr", @"effect\f000523001.fxr", @"ResourceList\f000000001.ffxreslist", @"ResourceList\f000523001.ffxreslist", @"tex\s00001.tpf");
        var some = File("some", "f1.FXR", "F000000002.fxr", "f2147483647.fxr", "x.ffxreslist", "f000000001.ffxreslist", "f2147483648.fxr", "s5.fxr", "f.fxr", "f3.fxr.bak");
        var one = File("one", "f000000001.ffxreslist", "f000523001.fxr");
        foreach (var (game, _, _) in Games) _group.Add<FfxbndGameReader>("an effect without a resource list", game, name, one, _ => { });
        _group.Add<FfxbndGameReader>("effects of any name without a resource list", Game.ER, name, some, _ => { });
        _group.Add<FfxbndGameReader>("nothing wrong", Game.ER, name, full, _ => { });
        _group.Add<FfxbndGameReader>("a game without these files", Game.DS2S, name, some, _ => { });
        _group.Add<FfxbndGameReader>("another archive", Game.ER, "c1000.anibnd", full, _ => { });
        _group.Add<FfxbndGameReader>("another kind of entries", Game.ER, name, full, d => d[0x31] = 0x54);
        _group.Add<FfxbndGameReader>("more files than fit", Game.ER, name, some, d => I32(d, 0xC, 0x1000));
        _group.Add<FfxbndGameReader>("an effect with its name outside the file", Game.ER, name, full, d => I32(d, 0x60, 0x10000));
        // Of the first generation, with or without a second size of each file
        foreach (var (kind, format) in new[] { ("sizes", Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Compression), ("no_sizes", Binder.Format.IDs | Binder.Format.Names2) })
        {
            var old = _group.File($"{kind}.bnd3", new BND3
            {
                Version = "07D7R6", Format = format, Files = [new(Binder.FileFlags.Flag1, 0, "s1.tpf", new byte[4]), new(Binder.FileFlags.Flag1, 1, "f2.fxr", new byte[4])],
            }.Write());
            _group.Add<FfxbndGameReader>($"a BND3 with {format}", Game.ER, name, old, _ => { });
            if (kind == "sizes") _group.Add<FfxbndGameReader>("a BND3 that says it has no names", Game.ER, name, old, d => d[0xC] = 0x44);
        }
        _group.Fuzz<FfxbndGameReader>(Game.NR, name, some, 100);
    }
}
