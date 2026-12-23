using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: params.</summary>
public sealed class GameReadParam : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    private const string Params = "sb-params/params";

    private GameReadFixtures _group;

    public void Generate(Fixtures fixtures)
    {
        _group = new GameReadFixtures(fixtures, "param");

        (Game Game, string Name, int Start, int Size)[] own =
        [
            (Game.ER, "ER_ShopLineupParam", 0x40, 24), (Game.NR, "NR_SpEffectParam", 0x40, 24), (Game.AC6, "AC6_ThrustersParam_NPC", 0x40, 24),
            (Game.SDT, "SDT_BulletParam", 0x40, 24), (Game.DS3, "SDT_BulletParam", 0x40, 24), (Game.DS2S, "DS2S_PLAYER_STATUS_PARAM", 0x40, 24),
            (Game.DS2, "DS2_WEAPON_PARAM", 0x40, 12), (Game.DS1R, "DS1R_NpcParam", 0x30, 12),
        ];
        foreach (var (game, name, start, size) in own)
        {
            void Edit(string what, Action<byte[]> edit) => _group.Add<ParamGameReader>(what, game, "TestParam.param", $"{Params}/{name}.param", edit);
            void Id(byte[] d, int row, uint id) => I32(d, start + row * size, id);

            Edit("nothing wrong", _ => { });
            Edit("a format version the newer games don't know", d => d[0x2D] = 1);
            Edit("rows that share an ID", d => { Id(d, 1, 0x80000001); Id(d, 2, 0x80000001); });
            Edit("rows out of order", d => { Id(d, 0, 7); Id(d, 1, uint.MaxValue); Id(d, 2, 6); });
            Edit("no type", d => { I32(d, 0xC, 0); I32(d, 0x10, 0); I32(d, 0x14, 0); });
        }

        Shared(Game.ER, "RandomAppearParam.param", "RandomAppearParam_m60.param", "ItemLotParam.param");
        Shared(Game.NR, "ItemTableParam.param", "Ceremony.param", "ItemLotParam.param");
        Shared(Game.SDT, "talkparam.param", "TalkParam.param.bak.param", "ItemLotParam.param");
        Shared(Game.DS1R, "default_AIStandardInfoBank.param", @"N:\param\LockCamParam.param", "ItemLotParam.param");

        var er = $"{Params}/ER_ShopLineupParam.param";
        void Add(string what, Action<byte[]> edit, Game game = Game.ER, string saveAs = "TestParam.param") => _group.Add<ParamGameReader>(what, game, saveAs, er, edit);

        _group.Add<ParamGameReader>("another file", Game.ER, "Test.param.txt", er, _ => { });
        _group.Add<ParamGameReader>("shorter than its header", Game.ER, "TestParam.PARAM", er, d => d[..0x2F]);
        Add("big endian", d => d[0x2C] = 0xFF);
        Add("big endian", d => d[0x2C] = 0xFF, Game.DS2);
        Add("a version of another game", d => d[0x2D] = 0x86);
        Add("a version of another game, unused", d => d[0x2D] = 0x80, Game.SDT, "default_EnemyBehaviorBank.param");
        Add("a version of another game, unused in another one", d => d[0x2D] = 0x80, Game.DS3, "default_EnemyBehaviorBank.param");
        Add("more rows than fit", d => d[0xB] = 0x7F);
        Add("the type outside the file", d => I32(d, 0x10, (uint)d.Length));
        Add("the type outside the file, in a game that looks", d => I32(d, 0x10, (uint)d.Length), Game.NR);
        Add("row data outside the file", d => { I32(d, 0x48, (uint)d.Length); BinaryPrimitives.WriteInt64LittleEndian(d.AsSpan(0x60), -1); });
        Add("row data in the list of rows", d => { I32(d, 0x40, 0xFFFFFFFE); I32(d, 0x48, 0x87); });

        // How the version decides where the rows are
        foreach (var (flags, more) in new (byte, byte)[] { (2, 2), (3, 2), (4, 0), (4, 2), (0x84, 2), (5, 2), (0x85, 0), (0x85, 2) })
            Add($"format {flags:X2} {more:X2}", d => (d[0x2D], d[0x2E]) = (flags, more));
        Add("32-bit offset of the type", d => { d[0x2D] = 5; I32(d, 0xC, 0x20); });

        // More than are kept for each rule
        _group.Add<ParamGameReader>("many rows that share an ID", Game.DS2, "WEAPON_PARAM.param", $"{Params}/DS2_WEAPON_PARAM.param",
            d => { for (var i = 0; i < 24; i++) I32(d, 0x40 + 12 * i, 5); });

        foreach (var (game, name, _, _) in own)
            _group.Fuzz<ParamGameReader>(game, "TestParam.param", $"{Params}/{name}.param", 150);
        foreach (var name in new[] { "DB_ActionButtonParam", "DB_NT_ActionButtonParam", "BB_BehaviorParam", "DES_SpEffect" })
            _group.Fuzz<ParamGameReader>(Game.ER, "TestParam.param", $"{Params}/{name}.param", 50);
        _group.Save();
    }

    private static void I32(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at), value);

    /// <summary>Two rows with one ID, in params where the game's own have them and in others.</summary>
    private void Shared(Game game, params string[] names)
    {
        var (file, start, size) = game == Game.DS1R ? ("DS1R_NpcParam", 0x30, 12) : ("ER_ShopLineupParam", 0x40, 24);
        foreach (var name in names)
            _group.Add<ParamGameReader>($"rows that share an ID in {name}", game, name, $"{Params}/{file}.param", d => { I32(d, start, 9); I32(d, start + size, 9); });
    }
}
