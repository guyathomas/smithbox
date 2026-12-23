using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>
/// The game file check: time acts, in each way a game loads them. Dark Souls Remastered has 32-bit offsets; Dark Souls III, Sekiro and
/// Elden Ring share one loader; the one of Armored Core VI and Nightreign follows links, and in Nightreign event groups can be wide.
/// </summary>
public sealed class GameReadTae : IFixtureGenerator
{
    private const string Name = "a00.tae";

    public string Crate => "sb-gameread";

    /// <summary>A time act, with where its parts are</summary>
    private readonly struct Act(byte[] data, bool wide)
    {
        public bool Wide => wide;
        public byte[] Data => data;
        private int Size => wide ? 8 : 4;

        public int Get(int at) => wide ? (int)BinaryPrimitives.ReadInt64LittleEndian(data.AsSpan(at)) : BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(at));

        /// <summary>Changes an offset</summary>
        public void Set(int at, long value)
        {
            if (wide) BinaryPrimitives.WriteInt64LittleEndian(data.AsSpan(at), value);
            else BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), (uint)value);
        }

        public uint Read(int at) => BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(at));
        public void Write(int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), value);
        public void Write(int at, float value) => BinaryPrimitives.WriteSingleLittleEndian(data.AsSpan(at), value);

        public int BlockCount => wide ? 0x18 : 0x14;
        public int BlockField => wide ? 0x20 : 0x18;
        public int Parts => Get(wide ? 0x28 : 0x1C);
        public int Block => Get(BlockField);
        public int Entry(int animation) => Get(Block + 8) + animation * 2 * Size;
        public int BodyField(int animation) => Entry(animation) + Size;
        public int Body(int animation) => Get(BodyField(animation));
        public int RangesField => Block + (wide ? 0x10 : 0xC);
        public int Ranges => Get(RangesField);
        public int Range(int i) => Get(Ranges + Size) + i * (wide ? 0x10 : 0xC);
        public int NamesField => Block + (wide ? 0x18 : 0x10);

        public int EventCount(int animation) => Body(animation) + (wide ? 0x20 : 0);
        public int EventsField(int animation) => Body(animation) + (wide ? 0 : 4);
        public int Event(int animation, int i) => Get(EventsField(animation)) + i * 3 * Size;
        public int GroupCount(int animation) => Body(animation) + (wide ? 0x24 : 8);
        public int GroupsField(int animation) => Body(animation) + (wide ? 8 : 0xC);
        public int Group(int animation) => Get(GroupsField(animation));
        public int InfoField(int animation) => Body(animation) + 0x18;
        public int Info(int animation) => Get(InfoField(animation));
        public int Next(int field) => field + Size;
    }

    /// <summary>What can be wrong in each of the formats. The files have animations 0 to 2 and 100, the third of which imports one.</summary>
    private static readonly (string Name, Action<Act> Edit)[] Edits =
    [
        ("another version", a => a.Write(8, 0x10009)),
        ("no animation list", a => a.Write(a.BlockCount, 0)),
        ("no offset of the animation list", a => a.Set(a.BlockField, 0)),
        ("more animation lists than fit", a => a.Write(a.BlockCount, uint.MaxValue)),
        ("two animation lists", a => a.Write(a.BlockCount, 2)),
        ("too many entries in the list of lists", a => a.Write(a.Parts, 0x10000)),
        ("the list of lists has no offset", a => a.Set(a.Next(a.Parts), 0)),
        ("no offset of the animations", a => a.Set(a.Block + 8, 0)),
        ("an animation without data", a => a.Set(a.BodyField(1), 0)),
        ("an animation with data outside", a => a.Set(a.BodyField(1), 0x7FFFFFF0)),
        ("two animations with the same data", a => a.Set(a.BodyField(1), a.Body(0))),
        ("no offset of the ID ranges", a => a.Set(a.Next(a.Ranges), 0)),
        ("a backwards ID range", a => a.Write(a.Range(0), 9)),
        ("an ID range that is too long", a => a.Write(a.Range(0) + 4, 90)),
        ("animations in another order", a => { a.Write(a.Entry(0), 1); a.Write(a.Entry(1), 0); }),
        ("an animation twice", a => a.Write(a.Entry(1), 0)),
        ("names outside", a => a.Set(a.NamesField, 0x7FFFFFF0)),
        ("too many events", a => a.Write(a.EventCount(0), 0x10001)),
        ("no offset of the events", a => a.Set(a.EventsField(0), 0)),
        ("more events than fit", a => a.Write(a.EventCount(0), 0x1000)),
        ("no source info", a => a.Set(a.InfoField(0), 0)),
        ("another source type", a => a.Write(a.Info(0), 2)),
        ("an import from nowhere", a => a.Set(a.Next(a.Info(2)), 0)),
        ("a source without source info", a => a.Set(a.Next(a.Info(0)), 0)),
        ("a time that is not a number", a => a.Write(a.Get(a.Event(0, 0)), float.NaN)),
        ("an event that ends before it starts", a => a.Write(a.Get(a.Event(0, 1)), 123.45678f)),
        ("an event without data", a => a.Set(a.Next(a.Next(a.Event(0, 1))), 0)),
        ("an event without parameters", a => a.Set(a.Next(a.Get(a.Next(a.Next(a.Event(0, 1))))), 0)),
        ("event 16 without parameters", a => { var data = a.Get(a.Next(a.Next(a.Event(0, 1)))); a.Write(data, 16); a.Set(a.Next(data), 0); }),
        ("event 17 without parameters", a => { var data = a.Get(a.Next(a.Next(a.Event(0, 1)))); a.Write(data, 17); a.Set(a.Next(data), 0); }),
        ("no offset of the event groups", a => a.Set(a.GroupsField(0), 0)),
        ("more event groups than fit", a => a.Write(a.GroupCount(0), 0x1000)),
        ("no event groups", a => a.Write(a.GroupCount(0), 0)),
        ("a group with too many events", a => a.Set(a.Group(0), 0x10001)),
        ("a group of what is no event", a => a.Write(a.Get(a.Next(a.Group(0))), 0x44)),
        ("a group with the events of another", a => a.Set(a.Next(a.Group(0)), a.Get(a.Next(a.Group(1))))),
        ("a group with data outside", a => a.Set(a.Next(a.Next(a.Group(0))), 0x7FFFFFF0)),
    ];

    /// <summary>The same rules, broken in another way</summary>
    private static readonly (string Name, Action<Act> Edit)[] MoreEdits =
    [
        ("no offset of animations that wouldn't fit", a => { a.Write(a.Block + 4, 0x10000); a.Set(a.Block + 8, 0); }),
        ("a group without an offset", a => a.Set(a.Next(a.Group(0)), 0)),
        ("an event without times", a => { a.Set(a.Event(0, 1), 0); a.Set(a.Next(a.Event(0, 1)), 0); }),
        ("more animations than fit", a => a.Write(a.Block + 4, 0x10000)),
        ("more ID ranges than fit", a => a.Write(a.Ranges, 0x10000)),
        ("no animations", a => a.Write(a.Block + 4, 0)),
        ("no ID ranges", a => a.Set(a.RangesField, 0)),
        ("an ID range that starts between animations", a => a.Set(a.Range(0) + 8, a.Entry(0) + 4)),
        ("a group with fewer than no events", a => a.Set(a.Group(0), -1)),
        ("a group with one event less", a => a.Set(a.Group(0), 1)),
    ];

    /// <summary>Those of the above that a loader with links or wide groups treats in its own way</summary>
    private static readonly string[] NewerEdits =
    [
        "another version", "two animations with the same data", "no offset of the event groups", "a group with too many events",
        "a group with one event less", "a group of what is no event", "a group with the events of another", "an event without parameters",
    ];

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "tae");
        var sekiro = group.File("sekiro.tae", NewTae(TAE.TAEFormat.SDT, 0, 1, 2, 100).Write());
        var ds3 = group.File("ds3.tae", NewTae(TAE.TAEFormat.DS3, 0, 1, 2, 100).Write());
        var first = group.File("first.tae", NewTae(TAE.TAEFormat.DS1, 0, 1, 2, 100).Write());
        // Scholar of the First Sin marks its wide event groups as Nightreign does
        var wide = NewTae(TAE.TAEFormat.SOTFS, 0, 1, 2, 100).Write();
        wide[8] = 0xD;
        var wideGroups = group.File("wide_groups.tae", wide);

        void Edit(Game game, string path, string name, Action<Act> edit, string saveAs = Name) =>
            group.Add<TaeGameReader>(name, game, saveAs, path, d => edit(new Act(d, path != first)));

        foreach (var (game, path) in new[]
        {
            (Game.ER, sekiro), (Game.NR, wideGroups), (Game.AC6, sekiro), (Game.SDT, sekiro), (Game.DS3, ds3), (Game.DS1R, first), (Game.DS2S, sekiro),
            (Game.DS2, sekiro), (Game.ER, ds3), (Game.ER, first), (Game.NR, sekiro), (Game.DS1R, sekiro),
        })
            Edit(game, path, "as C# writes it", _ => { });

        foreach (var (name, edit) in Edits)
        {
            Edit(Game.ER, sekiro, name, edit);
            Edit(Game.DS1R, first, name, edit);
        }
        foreach (var (name, edit) in MoreEdits) Edit(Game.ER, sekiro, name, edit);
        foreach (var (name, edit) in Edits.Concat(MoreEdits).Where(e => NewerEdits.Contains(e.Name))) Edit(Game.NR, wideGroups, name, edit);
        void Same(Game game, string path, string name, string saveAs = Name) => Edit(game, path, name, Edits.First(e => e.Name == name).Edit, saveAs);
        Same(Game.SDT, sekiro, "event 16 without parameters");
        Same(Game.SDT, sekiro, "event 17 without parameters");
        Same(Game.SDT, sekiro, "event 17 without parameters", "c0000.tae");
        Same(Game.DS1R, first, "an event without parameters", "scn180000.remobnd");
        Same(Game.AC6, sekiro, "two animations with the same data");

        // These games have another animation format
        Same(Game.DS2S, sekiro, "no animation list");
        Same(Game.DS2, sekiro, "no animation list");
        Edit(Game.DS1R, first, "a group that points between events", a => a.Write(a.Get(a.Next(a.Group(0))), (uint)a.Event(0, 0) + 4));

        // The IDs of what an animation imports are only looked at by the loaders after the first
        void NoImport(Act a) => a.Write(a.Get(a.Next(a.Info(2))) + 8, uint.MaxValue);
        Edit(Game.ER, sekiro, "an import of no animation", NoImport);
        Edit(Game.DS3, ds3, "an import of no animation", NoImport, "c0000.tae");
        Edit(Game.DS1R, first, "an import of no animation", NoImport);

        foreach (var (game, path) in new[] { (Game.ER, sekiro), (Game.AC6, sekiro), (Game.NR, wideGroups) })
        {
            Edit(game, path, "a link to another time act", a => a.Data[a.Entry(1) + 4] = 1);
            Edit(game, path, "data that is marked as loaded", a => a.Data[a.Body(1) + 0x2C] = 0x80);
            Edit(game, path, "no file info", a => a.Set(0x10, 0));
            Edit(game, path, "file info outside", a => a.Set(0x10, 0x7FFFFFF0));
        }
        Edit(Game.NR, wideGroups, "wide groups that are marked as narrow", a => a.Data[a.Get(0x10) + 9] = 0);
        Edit(Game.NR, sekiro, "narrow groups that are marked as wide", a => a.Data[a.Get(0x10) + 9] = 1);

        Edit(Game.DS1R, first, "a first number that is too low", a => a.Data[0x20] = 1);
        Edit(Game.DS1R, first, "a second number that is too low", a => a.Data[0x22] = 0);
        Edit(Game.DS1R, first, "a header with a smaller size", a => a.Write(0xC, a.Read(0xC) - 1));
        Edit(Game.DS1R, first, "a header with a larger size", a => a.Write(0xC, a.Read(0xC) + 0x10));

        foreach (var (game, path) in new[] { (Game.ER, sekiro), (Game.DS1R, first) })
        {
            group.Add<TaeGameReader>("an empty file", game, Name, path, _ => []);
            group.Add<TaeGameReader>("shorter than the header", game, Name, path, d => d[..0x37]);
            group.Add<TaeGameReader>("shorter than its first bytes", game, "A00.TAE", path, d => d[..3]);
            group.Add<TaeGameReader>("shorter than its first bytes, with another name", game, "a00.bin", path, d => d[..3]);
            group.Add<TaeGameReader>("another name", game, "a00.bin", path);
            Edit(game, path, "no time act", a => a.Data[0] = 0);
        }

        // In the second list, one animation has no data, which is only wrong in the first, and one has data outside
        foreach (var (game, path) in new[] { (Game.ER, sekiro), (Game.DS1R, first) })
            group.Add<TaeGameReader>("two lists with animations", game, Name, path, d =>
            {
                var (at, block, animation) = (d.Length, path == first ? 0x20 : 0x30, path == first ? 8 : 0x10);
                Array.Resize(ref d, at + 2 * (block + animation));
                var a = new Act(d, path != first);
                d.AsSpan(a.Block, block).CopyTo(d.AsSpan(at));
                a.Write(0xC, (uint)d.Length);
                a.Write(a.BlockCount, 2);
                a.Set(a.BlockField, at);

                var animations = at + 2 * block;
                a.Write(at + block + 4, 2);
                a.Set(at + block + 8, animations);
                a.Write(animations, 500);
                a.Write(animations + animation, 501);
                a.Set(animations + animation + animation / 2, 0x7FFFFFF0);
                return d;
            });

        int[] sparse = [.. Enumerable.Range(0, 22).Select(i => i * 100)];
        var many = group.File("many.tae", NewTae(TAE.TAEFormat.SDT, sparse).Write());
        var firstMany = group.File("first_many.tae", NewTae(TAE.TAEFormat.DS1, sparse).Write());
        foreach (var (game, path) in new[] { (Game.ER, many), (Game.DS1R, firstMany) })
        {
            void Many(string name, Action<Act> edit) => group.Add<TaeGameReader>(name, game, Name, path, d => edit(new Act(d, path == many)));
            Many("22 animations", _ => { });
            // All ranges have the six animations, so the check stops at the seventh. The last animation is in the one after it
            Many("ID ranges that overlap", a =>
            {
                a.Write(a.Block + 4, 6);
                a.Write(a.Entry(5), 702);
                for (var i = 0; i < 22; i++) { a.Write(a.Range(i) + 4, (uint)(i * 100 + 5)); a.Set(a.Range(i) + 8, a.Entry(0)); }
            });
            Many("two ID ranges with the same animation", a => { a.Write(a.Range(3), 200); a.Set(a.Range(3) + 8, a.Entry(0)); a.Write(a.Range(3) + 4, 210); });
        }

        const string scripts = "sb-scripts/tae";
        group.Add<TaeGameReader>("no animations and no ID ranges", Game.ER, Name, $"{scripts}/sdt_empty.bin");
        foreach (var (game, path, count) in new[]
        {
            (Game.ER, sekiro, 400), (Game.SDT, $"{scripts}/sdt_named.bin", 100), (Game.DS3, $"{scripts}/ds3_named.bin", 100), (Game.AC6, sekiro, 100),
            (Game.AC6, $"{scripts}/sdt_shared_bodies.bin", 100), (Game.NR, wideGroups, 400), (Game.NR, $"{scripts}/sotfs_named.bin", 50),
            (Game.DS1R, first, 400), (Game.DS1R, $"{scripts}/ds1_le_named.bin", 50), (Game.DS1R, firstMany, 50), (Game.ER, many, 50),
        })
            group.Fuzz<TaeGameReader>(game, Name, path, count);
        group.Save();
    }

    private static TAE NewTae(TAE.TAEFormat format, params int[] ids)
    {
        var tae = new TAE { Format = format, ID = 200000, Flags = [1, 0, 1, 2, 2, 1, 1, 1], EventBank = 21, Animations = [], SkeletonName = "c0000.hkt", SibName = "c0000.sib" };
        foreach (var (i, id) in ids.Index())
        {
            var animation = new TAE.Animation(id, i == 2
                ? new TAE.Animation.AnimMiniHeader.ImportOtherAnim { ImportFromAnimID = 100 }
                : new TAE.Animation.AnimMiniHeader.Standard { ImportHKXSourceAnimID = -1 }, $"a00_{id:D4}.hkx");
            for (var g = 0; g < (i < 2 ? 2 : 0); g++) animation.EventGroups.Add(new TAE.EventGroup(g * 16) { GroupData = { DataType = (TAE.EventGroup.EventGroupDataType)(g * 16) } });
            for (var e = 0; e < animation.EventGroups.Count * 2; e++)
                animation.Events.Add(new TAE.Event(e * 0.5f, e * 0.5f + 1, e == 0 ? 17 : 100 + e, 0, new byte[16], false) { Group = animation.EventGroups[e / 2] });
            tae.Animations.Add(animation);
        }
        return tae;
    }
}
