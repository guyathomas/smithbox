using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: effects of the older games.</summary>
public sealed class GameReadFfx : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    private const string Nodes = "sb-fx/fxr1", Objects = "sb-fx/ffxdlse";

    private GameReadFixtures _group;

    public void Generate(Fixtures fixtures)
    {
        _group = new GameReadFixtures(fixtures, "ffx");
        NodeFiles();
        ObjectFiles();
        _group.Save();
    }

    private static uint U32(byte[] d, int at) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(at));
    private static void I32(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at), value);
    private static void I64(byte[] d, int at, long value) => BinaryPrimitives.WriteInt64LittleEndian(d.AsSpan(at), value);

    private void NodeFiles()
    {
        // The game asks for a 1 at 0x1C, where these files have any number
        string Base(string name)
        {
            byte[] data = [.. _group.Load($"{Nodes}/ds1r_{name}.bin")];
            data[0x1C] = 1;
            return _group.File($"{name}.ffx", data);
        }
        var (small, graph) = (Base("small"), Base("graph1"));
        void Add(string what, Action<byte[]> edit) => _group.Add<FfxGameReader>(what, Game.DS1R, "f0000001.ffx", small, edit);
        // The list of links, and the list of nodes behind it
        int Links(byte[] d) => (int)U32(d, 0x10);
        int List(byte[] d) => Links(d) + (int)U32(d, 0x14) * 8;

        foreach (var name in new[] { "empty", "be_small", "loop", "garbage" })
            _group.Add<FfxGameReader>(name, Game.DS1R, "f0000001.ffx", $"{Nodes}/ds1r_{name}.bin", d => d[0x1C] = 1);
        Add("nothing wrong", _ => { });
        _group.Add<FfxGameReader>("nothing wrong, with more nodes", Game.DS1R, "f0000001.ffx", graph, _ => { });
        _group.Add<FfxGameReader>("the original Dark Souls", Game.DS1R, "f0000001.ffx", $"{Nodes}/ds1_small.bin", _ => { });
        _group.Add<FfxGameReader>("a game without these files", Game.DS3, "f0000001.ffx", small, _ => { });
        _group.Add<FfxGameReader>("another file", Game.DS1R, "f0000001.fxr", small, _ => { });

        _group.Add<FfxGameReader>("shorter than its header", Game.DS1R, "f0000001.FFX", small, d => d[..0x1F]);
        Add("another start", d => d[3] = 1);
        Add("a newer version", d => I32(d, 4, 0x20000));
        Add("not marked as 64-bit", d => d[0x1C] = 0xB);
        Add("data that starts in the header", d => I64(d, 8, 0x1F));
        Add("data that starts after its end", d => I64(d, 8, U32(d, 0x10) - 7));
        Add("data that starts behind every number", d => I64(d, 8, long.MaxValue));
        Add("more nodes than fit", d => I32(d, 0x18, uint.MaxValue));
        Add("a link outside the data", d => I64(d, Links(d) + 8, Links(d) - 7));
        Add("a link behind every number", d => I64(d, Links(d) + 8, long.MaxValue));
        Add("a link to something outside the data", d => I64(d, (int)U32(d, Links(d) + 8), -2));
        Add("a node outside the data", d => I64(d, List(d), 0x1F));
        Add("nodes of unknown types", d => { I32(d, (int)U32(d, List(d)), 141); I32(d, (int)U32(d, List(d) + 8), uint.MaxValue); });

        _group.Fuzz<FfxGameReader>(Game.DS1R, "f0000001.ffx", small, 200);
        _group.Fuzz<FfxGameReader>(Game.DS1R, "f0000001.ffx", graph, 100);
    }

    private void ObjectFiles()
    {
        const string full = $"{Objects}/ds2_random0.bin";
        void Add(string what, Action<byte[]> edit) => _group.Add<FfxGameReader>(what, Game.DS2S, "f0000001.ffx", full, edit);

        // Each object is the number of its class, a version, its length and what is in it
        int Effect(byte[] d)
        {
            var at = 0x17;
            for (var i = d[0x15]; i > 0; i--) at += 4 + (int)U32(d, at);
            return at;
        }
        int After(byte[] d, int at) => at + (int)U32(d, at + 6);
        int Second(byte[] d) => After(d, Effect(d) + 38);
        int States(byte[] d) => After(d, Second(d));
        int State(byte[] d) => States(d) + 14;
        int Action(byte[] d) => State(d) + 18;
        int Trigger(byte[] d)
        {
            var at = Action(d);
            for (var i = U32(d, State(d) + 10); i > 0; i--) at = After(d, at);
            return at;
        }
        int Resources(byte[] d) => After(d, States(d));

        foreach (var name in new[] { "empty", "all_types", "triggers" })
            _group.Add<FfxGameReader>(name, Game.DS2, "f0000001.ffx", $"{Objects}/ds2_{name}.bin", _ => { });
        _group.Add<FfxGameReader>("Demon's Souls", Game.DS2S, "f0000001.ffx", $"{Objects}/des_random1.bin", _ => { });

        _group.Add<FfxGameReader>("shorter than its header", Game.DS2S, "f0000001.ffx", full, d => d[..0x16]);
        Add("another start", d => d[0] = 0);
        Add("another version", d => d[5] = 2);
        Add("fewer class names than it says", d => d[0x16] = 1);
        Add("a class name without an end", d => I32(d, 0x17, uint.MaxValue));

        Add("fewer classes than are used", d => (d[0x15], d[Effect(d)]) = (d[0x15], 0));
        Add("another class", d => d[States(d)] = d[Effect(d)]);
        Add("a class with another name", d => d[0x1B] = 0xFF);
        Add("an object shorter than its header", d => I32(d, Second(d) + 6, 9));
        Add("an object longer than the one around it", d => I32(d, Second(d) + 6, 0xFFFFFFFF));
        Add("another version of each object", d =>
        {
            foreach (var at in new[] { Effect(d), Effect(d) + 38, Second(d), Second(d) + 18, States(d), State(d), Action(d), Action(d) + 14, Trigger(d), Trigger(d) + 14, Resources(d) })
                d[at + 2] = 7;
        });

        // Lengths that leave no room for what is inside
        Add("nothing after the effect's own values", d => I32(d, Effect(d) + 6, 47));
        Add("no lists in the effect", d => I32(d, Effect(d) + 6, (uint)(Second(d) - Effect(d))));
        Add("no resources in the effect", d => I32(d, Effect(d) + 6, (uint)(Resources(d) - Effect(d) + 9)));
        Add("a parameter without a type", d => I32(d, Second(d) + 18 + 6, 13));
        Add("parameters of unknown types", d => { I32(d, Second(d) + 28, 0); I32(d, After(d, Second(d) + 18) + 10, 96); });
        Add("the last type of a parameter", d => I32(d, Second(d) + 28, 95));
        Add("more parameters than fit", d => I32(d, Second(d) + 10, uint.MaxValue));
        Add("more states than fit", d => I32(d, States(d) + 10, 0x1000));
        Add("another object instead of an action", d => d[Action(d)] = d[Trigger(d)]);
        Add("more actions than fit", d => I32(d, State(d) + 10, 0x1000));
        Add("a trigger without a condition", d => I32(d, Trigger(d) + 6, 23));
        Add("another object instead of a condition", d => d[Trigger(d) + 14] = d[Effect(d)]);
        Add("no list of resources", d => d[Resources(d) + 10] = d[Effect(d)]);
        Add("more resources than fit", d => I32(d, Resources(d) + 12, 0x10000));
        Add("fewer lists of resources", d => I32(d, Resources(d) + 6, 32));

        _group.Fuzz<FfxGameReader>(Game.DS2S, "f0000001.ffx", full, 200);
        _group.Fuzz<FfxGameReader>(Game.DS2, "f0000001.ffx", $"{Objects}/ds2_triggers.bin", 80);
    }
}
