using System.Text;
using SoulsFormats;
using Files = Smithbox.Parity.FormatFixtures<SoulsFormats.BHV>;

namespace Smithbox.Parity;

/// <summary>Behavior state machines (BHV): every version, as the three kinds of files.</summary>
public sealed class BhvFixtures : IFixtureGenerator
{
    public string Crate => "sb-scripts";

    private Random _random;

    public void Generate(Fixtures fixtures)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        _random = new Random(66);
        var files = new Files(fixtures, "bhv", Values);

        foreach (short version in new short[] { 5, 6, 10, 12 })
        {
            files.Save($"{version}_empty", new BHV { Version = version, Preamble = [], StructCSize = 0x50 });
            files.Save($"{version}_weapon", Full(version, 0x40, 3));
            files.Save($"{version}_base", Full(version, 0xE0, 4));
        }

        files.Save("default", new BHV());
        // No strings is not the same as an empty table
        files.Save("empty_strings", new BHV { Strings = [] });
        // Lists that end the file, or have nothing after them to end their data
        var bhv = new BHV { Preamble = new byte[0x24], StructDs = { new() { Unk10 = -1 } } };
        bhv.States.Add(new() { ID = 1, Data = [1, 2, 3] });
        files.Save("state_only", bhv);
        bhv = new BHV { StructCSize = 0, StructCs = { Array.Empty<byte>(), Array.Empty<byte>() } };
        bhv.States.Add(new() { Transitions = { new() { Conditions = { new() { Type = 4, Data = [9] } } } } });
        files.Save("struct_c_of_nothing", bhv);

        files.SaveEdited("12_base", b =>
        {
            b.States.RemoveAt(1);
            b.States[0].Transitions.Insert(0, new() { TargetStateIndex = 2 });
            b.States[1].Data = [];
            b.States.Add(new());
            b.Strings.Add("追加");
            b.StructDs.RemoveAt(0);
        });
        // A version that is known to have existed but isn't read, with animations of the next size
        files.SaveEdited("6_base", b =>
        {
            b.Version = 7;
            b.Animations = [new byte[0x60]];
            b.StructCSize = -1;
            b.StructCs.Clear();
            b.Strings = null;
        });
        files.SaveEdited("5_empty", b => b.StructDs.Add(new() { Unk10 = 1 }));
        files.SaveDamaged(new Random(3), 90);
    }

    private BHV Full(short version, int preamble, int stateCount)
    {
        var bhv = new BHV
        {
            Version = version, Unk02 = 3, Preamble = Bytes(preamble), StructCSize = 0x24,
            Strings = preamble == 0xE0 ? ["Idle", "", "歩く", "ｶﾅ\\~"] : null
        };
        for (int s = 0; s < stateCount; s++)
        {
            // The last states have nothing, so that their offsets are where something else starts
            bool isLast = s == stateCount - 1;
            var state = new BHV.State(bhv.StateSize)
            {
                ID = (short)(s * 3 - 1), Kind = (short)s, Body = Bytes(bhv.StateSize - 0x10), Data = Bytes(isLast ? 0 : s * 7)
            };
            for (int t = 0; t < (isLast ? 0 : 3 - s); t++)
            {
                var transition = new BHV.Transition { TargetStateIndex = t, Params = Bytes(t == 2 ? 0 : 0x1C) };
                for (int c = 0; c < t; c++)
                {
                    transition.Conditions.Add(new()
                    {
                        Type = (byte)_random.Next(60), Unk02 = 1, Unk03 = (byte)c, Unk08 = (byte)t, Unk0B = (byte)s,
                        Data = Bytes(c * 5)
                    });
                }
                state.Transitions.Add(transition);
            }
            bhv.States.Add(state);
        }
        for (int i = 0; i < stateCount; i++)
            bhv.Animations.Add(Bytes(bhv.AnimationSize));
        for (int i = 0; i < 2; i++)
            bhv.StructCs.Add(Bytes(bhv.StructCSize));
        for (int i = 0; i < 3; i++)
        {
            var d = new BHV.StructD { Unk10 = i - 1 };
            for (int a = 0; a < i; a++)
                d.StructDAs.Add(Bytes(bhv.StructDASize));
            bhv.StructDs.Add(d);
        }
        return bhv;
    }

    private byte[] Bytes(int length)
    {
        var bytes = new byte[length];
        _random.NextBytes(bytes);
        return bytes;
    }

    private static IEnumerable<int[]> Records(IEnumerable<byte[]> records) => records.Select(Files.Ints);

    private static object Values(BHV bhv) => new
    {
        version = bhv.Version,
        unk02 = bhv.Unk02,
        preamble = Files.Ints(bhv.Preamble),
        states = bhv.States.Select(s => new
        {
            id = s.ID,
            kind = s.Kind,
            body = Files.Ints(s.Body),
            data = Files.Ints(s.Data),
            transitions = s.Transitions.Select(t => new
            {
                target_state_index = t.TargetStateIndex,
                conditions = t.Conditions.Select(c => new
                {
                    type = c.Type, unk02 = c.Unk02, unk03 = c.Unk03, unk08 = c.Unk08, unk0b = c.Unk0B, data = Files.Ints(c.Data)
                }),
                @params = Files.Ints(t.Params)
            })
        }),
        animations = Records(bhv.Animations),
        struct_c_size = bhv.StructCSize,
        struct_cs = Records(bhv.StructCs),
        struct_ds = bhv.StructDs.Select(d => new { unk10 = d.Unk10, struct_das = Records(d.StructDAs) }),
        strings = bhv.Strings
    };
}
