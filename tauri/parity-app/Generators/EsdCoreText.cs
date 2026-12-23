using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.EsdEditor;
using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.EsdCoreTextFixtures;

/// <summary>
/// Expressions of ESDs as text and back, the catalogues with the names and roles that follow from them, and what the search
/// and the checks find in generated files. Code is in hex.
/// </summary>
public sealed class EsdCoreText : IFixtureGenerator
{
    public string Crate => "ed-esd";

    private const string Folder = "esd_core/text";

    private Fixtures Fixtures;
    private Random Random;
    private EsdKindCatalog Catalog;

    /// <summary>The places that text is given for: a test, an enum, an enum that isn't there</summary>
    private readonly EsdArgDef[] Places = [null, new() { Name = "kind", Type = "enum", Enum = "ItemKind" }, new() { Name = "other", Type = "enum", Enum = "Nope" }];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Fixtures = fixtures;
        Catalogues();
        Expressions();
        Texts();
        Edits();
        Machines();
    }

    #region Catalogues

    private void Catalogues()
    {
        Fixtures.Bytes($"{Folder}/catalog.json", JsonSerializer.SerializeToUtf8Bytes(NewCatalog(), Options));
        Catalog = EsdCatalog.Load(Path.Join(Fixtures.Directory, Folder, "catalog.json")).For(EsdScriptKind.Talk);
        string[] names = ["GetEventFlag", "Alpha", "OldOnly", "Beta", "Gamma", "Shared", "Zeta", "Eta", "Theta", "Not An Identifier", "f12", "f-12", "f+12", "f 12", "f", "f3000000000", "f99999999999999999999",
            "F12", "call", "arg0", "Empty", "", "Überprüfe", "名前１", "Ⅷ", "\U00010400x", "_x", "1st", "beta"];
        Json("names.json", names.Select(name => new { name, id = EsdExprText.FunctionId(Catalog, name), without = EsdExprText.FunctionId(null, name) }));
        Json("item_params.json", new[] { "Weapon", "PROTECTOR", "armor", "Accessory", "ring", "Talisman", "goods", "Item", "Gem", "AshOfWar", "Ash of War", "", "weapons" }
            .Select(name => new { name, param = EsdRoles.ItemParam(name) }));
        Json("catalog_dump.json", Dump("ER", Catalog).Concat(Roles("DS1R", Catalog)).Concat(Roles("DB_NT", Catalog)).Concat(Roles("DB", Catalog)));

        var folder = Path.GetFullPath(Path.Join(Fixtures.Directory, "../../../../../src/Smithbox.Data/Assets/ESD/Catalogues"));
        var cases = new List<object>();
        foreach (var game in Enum.GetValues<ProjectType>())
        {
            if (EsdCatalog.FileName(game) is not { } name)
                continue;
            var catalog = EsdCatalog.Load(Path.Join(folder, $"{name}.json"));
            foreach (var kind in Enum.GetValues<EsdScriptKind>())
            {
                if (catalog.For(kind) is not { } of)
                    continue;
                var lines = Dump(game.ToString(), of);
                cases.Add(new
                {
                    game = (int)game,
                    kind = kind.ToString(),
                    functions = of.Functions.Count,
                    numbered = of.Functions.Keys.Where(id => EsdExprText.FunctionName(of, id) != of.Functions[id].Name),
                    lines = lines.Count,
                    hash = Hash(string.Join('\n', lines))
                });
            }
        }
        Json("catalogues.json", cases);
    }

    /// <summary>Everything that a catalogue says</summary>
    private static List<string> Dump(string game, EsdKindCatalog catalog)
    {
        var lines = new List<string> { catalog.Kind };
        string Call(EsdCallDef d) => $"{d.Name ?? "~"} old {string.Join(' ', d.OldNames)} comment {d.Comment ?? "~"} seen {d.Seen} required {d.RequiredArgs}";
        void Args(EsdCallDef d) => lines.AddRange(d.Args.Select(a => $"arg {a.Name ?? "~"} type {a.Type} role {a.Role ?? "~"} enum {a.Enum ?? "~"} optional {a.Optional} comment {a.Comment ?? "~"}"));
        foreach (var ((bank, id), def) in catalog.Commands)
        {
            lines.Add($"command {bank}:{id} {def.Bank}:{def.Id} {Call(def)}");
            Args(def);
        }
        foreach (var (id, def) in catalog.Functions)
        {
            lines.Add($"function {id} {def.Id} {Call(def)} returns {def.ReturnName ?? "~"} type {def.ReturnType ?? "~"} enum {def.ReturnEnum ?? "~"} binary {def.BinaryReturn} text {EsdExprText.FunctionName(catalog, id)}");
            lines.Add($"ids {string.Join(' ', def.OldNames.Prepend(def.Name).Where(n => n != null).Select(n => EsdExprText.FunctionId(catalog, n)?.ToString() ?? "~"))}");
            Args(def);
        }
        foreach (var (name, def) in catalog.Enums)
            lines.Add($"enum {name} {def.Name} {string.Join(' ', def.Values.Select(v => $"{v.Key}={v.Value}"))}");
        lines.AddRange(Roles(game, catalog));
        return lines;
    }

    private static IEnumerable<string> Roles(string game, EsdKindCatalog catalog) =>
        from def in catalog.Commands.Values.Concat(catalog.Functions.Values)
        from index in Enumerable.Range(0, def.Args.Count + 1)
        let role = EsdRoles.Of(game, def, index)
        where role.Kind != EsdRoleKind.None
        select $"{game} {def.Id} {index} {role.Kind} {string.Join(' ', role.Params)}{role.Fmg}{(role.Selector < 0 ? "" : role.Selector.ToString())}";

    private static object NewCatalog()
    {
        static object Arg(string name, string type = "int", string role = null, string @enum = null, bool optional = false) => new { Name = name, Type = type, Role = role, Enum = @enum, Optional = optional };
        static object Function(int id, string name, string[] old, params object[] args) => new { Id = id, Name = name, OldNames = old, Args = args, Seen = id % 2 == 0, BinaryReturn = id % 3 == 0, Returns = id % 5 == 0 ? new { Name = "result", Type = "enum", Enum = "ItemKind" } : null };
        var functions = new[]
        {
            Function(14, "Replaced", null),
            Function(15, "GetEventFlag", null, Arg("eventFlagId", role: "EventFlag")),
            Function(57, "Alpha", null, Arg("kind", "enum", "ItemType", "ItemKind"), Arg("itemId", role: "Item"), Arg("count", optional: true)),
            Function(58, "Alpha", null),
            Function(59, null, ["OldOnly", "OldToo"], Arg(null, null)),
            Function(60, "Beta", ["Gamma", "Alpha"], Arg("kind", "enum", @enum: "ItemKind"), Arg("x", "float")),
            Function(61, "Gamma2", ["Shared"], Arg("kind", "enum", @enum: "Nope")),
            Function(62, "Delta", ["Shared", "Beta"]),
            Function(63, "Not An Identifier", ["Neither is this"]),
            Function(64, "f12", null),
            Function(65, "call", null),
            Function(66, "arg0", null),
            Function(67, "Überprüfe", null),
            Function(68, "名前１", ["Ⅷ"]),
            Function(69, "\U00010400x", null),
            Function(70, "_x", null),
            Function(71, "1st", null),
            Function(72, "", ["Empty", ""]),
            Function(90, "Zeta", ["Zeta", "Eta"]),
            Function(91, "Iota", ["Theta", "Theta"]),
            Function(-5, "Negative", null, Arg("a", "float", optional: true), Arg("b", "string"), Arg("c", "bool")),
            Function(80, "Many", null, Arg("a", "float"), Arg("b", "string"), Arg("c", "enum", @enum: "ItemKind"), Arg("d", null), Arg("e", "bool", optional: true), Arg("f"), Arg("g"), Arg("h")),
            Function(14, "Last", null),
        };
        string[] hints = [null, "Talk", "Shop", "Lot", "ActionButton", "Goods", "Gesture", "Item", "ItemType", "EventFlag", "Machine", "Action"];
        string[] names = [null, "talk_Param_Row", "talkId", "endShopLineupParam", "endParamId", "endId", "shopLineupParamStart", "shopId2", "ItemLotParam_id", "itemLotId", "actionButtonParamId", "spEffectId", "goodsId", "gestureId",
            "bonfireWarpId", "bonfireWarpParamId", "itemId", "new_item_id", "itemIdToReplace", "itemType", "itemCategory", "item_type", "eventFlag", "Flag_ID", "flags", "flagState", "flagBitsFlag", "statusFlagId", "textId", "helpTextId", "msgId", "msgIds",
            "chrEntityId", "entityId", "machineId", "value"];
        var commands = hints.Select((hint, i) => (object)new { Bank = 1, Id = i, Name = $"Hint{i}", Args = new[] { Arg("value", role: hint) } }).ToList();
        commands.AddRange(names.Select((name, i) => new { Bank = 1, Id = 100 + i, Name = $"Named{i}", Args = new[] { Arg(name) } }));
        commands.AddRange(
        [
            new { Bank = 1, Id = 200, Name = "ShowTextEffect", Args = new[] { Arg("textId"), Arg("flagId", role: "Item") } },
            new { Bank = 1, Id = 201, Name = "Item", Args = new[] { Arg("itemId"), Arg("ItemCategory", "enum", @enum: "ItemKind"), Arg("itemType"), Arg("eventFlagId", optional: true), Arg("last", "float") } },
            new { Bank = 1, Id = 202, Name = "ItemOfItself", Args = new[] { Arg("itemId", role: "ItemType"), Arg("itemType") } },
            new { Bank = 1, Id = 203, OldNames = new[] { "Older", "Oldest" }, Comment = "Zeile\n„zwei“", Args = new[] { Arg("a", optional: true), Arg("b") } },
            new { Bank = 1, Id = 204, Name = "ItemWithoutType", Args = new[] { Arg("itemId"), Arg("item_type") } },
            new { Bank = 5, Id = 1, Name = "OtherBank", Args = new[] { Arg("flagId") } },
            new { Bank = 6, Id = 1, Name = "NotOfTheGame", Args = new[] { Arg("flagId") } },
        ]);
        (long, string)[] values = [(0, "Weapon"), (1, "Armor"), (0, "Second"), (3, "Goods"), (4, "Dup"), (5, "Dup"), (6, "CallDone"), (7, "arg3"), (8, "r5"), (9, "f7"), (10, "Not Id"), (5000000000, "Big"), (-1, "Minus"),
            (12, "op9A"), (13, "call"), (14, "r9"), (15, "fx"), (16, "Größe"), (17, "f99999999999999999999"), (18, "arg"), (19, "arg3000000000"), (20, "f"), (21, ""), (22, "CallStatus"), (23, "op8D")];
        var kind = new { Kind = "TALK", Commands = commands, Functions = functions, Enums = new[] { new { Name = "ItemKind", Values = values.Select(v => new { Value = v.Item1, Name = v.Item2 }) } } };
        return new { Game = "Test", Source = "Generated", Kinds = new object[] { new { Kind = "Talk" }, kind, new { Kind = "Event" } } };
    }

    #endregion

    #region Expressions

    private static readonly float[] Floats = [0, -0f, 1, 1.5f, -2.25f, 0.1f, 1e20f, 1e-10f, 16777216, 123456.789f, 1e9f, 1e10f, float.MaxValue, float.Epsilon, float.NaN, float.PositiveInfinity, float.NegativeInfinity];
    private static readonly double[] Doubles = [0, -0d, 1, 0.1, -1234.5678, 1e15, 1e16, 1e17, 1e18, 123456789012345678, 1e-5, 0.0001, double.MaxValue, double.Epsilon, double.NaN, double.PositiveInfinity, double.NegativeInfinity];
    private static readonly string[] Strings = ["", "a", "say \"hi\"", "back\\slash\\", "line\nbreak\r\ttab", "äß日本", "\U0001F600!", "\uFFFD", "' , ( ] =", "\\n"];
    private static readonly int[] Functions = [0, 14, 15, 57, 58, 59, 60, 61, 64, 65, 66, 67, 68, 70, 80, -5, 12, 1000000];

    private EsdExprNode Expression(int depth)
    {
        EsdExprNode Node(EsdExprKind kind, int op, params EsdExprNode[] children) => new() { Kind = kind, Op = (byte)op, Children = [.. children] };
        if (depth <= 0 || Chance(0.15))
        {
            switch (Random.Next(12))
            {
                case 0:
                    var f = Chance(0.7) ? Any(Floats) : BitConverter.Int32BitsToSingle(Random.Next());
                    return new() { Kind = EsdExprKind.Float, Op = 0x80, FloatValue = f };
                case 1:
                    var d = Chance(0.7) ? Any(Doubles) : BitConverter.Int64BitsToDouble(Random.NextInt64());
                    return new() { Kind = EsdExprKind.Double, Op = 0x81, FloatValue = d };
                case 2: return new() { Kind = EsdExprKind.String, Op = 0xA5, StringValue = Any(Strings) };
                case 3: return Node(EsdExprKind.Leaf, Random.Next(0xAF, 0xB7));
                case 4: return Node(EsdExprKind.Leaf, Random.Next(0xB9, 0xBB));
                case 5: return new() { Kind = EsdExprKind.Int, Op = 0x82, IntValue = Random.Next(-70, 70) };
                case 6: return EsdExprNode.Integer(Random.Next(int.MinValue, int.MaxValue));
                default: return EsdExprNode.Integer(Random.Next(-3, 24));
            }
        }
        EsdExprNode Next() => Expression(depth - 1);
        switch (Random.Next(10))
        {
            case < 4: return Node(EsdExprKind.Binary, Any(new[] { 0x8C, 0x8E, 0x8F, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x98, 0x99 }), Next(), Next());
            case 4 or 5: return Node(EsdExprKind.Unary, Any(new[] { 0xA6, 0xB7 }), Next());
            case 6: return Node(EsdExprKind.Unary, Any(new[] { 0x8D, 0x9A, 0xA7, 0xAB, 0xAE, 0xB8, 0xB8 }), Next());
            default:
                var args = Random.Next(Chance(0.8) ? 4 : 7);
                return Node(EsdExprKind.Call, 0x84 + args, [Chance(0.9) ? EsdExprNode.Integer(Any(Functions)) : Next(), .. Enumerable.Range(0, args).Select(_ => Next())]);
        }
    }

    private void Expressions()
    {
        Random = new Random(30);
        var nodes = Enumerable.Range(0, 500).Select(i => (Expression(i % 5), Any(Enumerable.Range(0, Places.Length)))).ToList();
        // Each value of the enum, and those next to them
        nodes.AddRange(Enumerable.Range(-2, 27).Select(value => (EsdExprNode.Integer(value), 1)));
        nodes.AddRange(new[] { -1, 0, 1 }.Select(index => (new EsdExprNode { Kind = EsdExprKind.Unary, Op = 0xB8, Children = [EsdExprNode.Integer(index)] }, 0)));
        var cases = new List<object>();
        foreach (var (node, place) in nodes)
        {
            var code = EsdExpr.Encode(node);
            var text = EsdExprText.Format(node, Catalog, Places[place]);
            cases.Add(new
            {
                code = Hex(code),
                place,
                text,
                without = EsdExprText.Format(node, null) is var other && other != text ? other : null,
                plain = EsdExpr.Text(node),
                canonical = Hex(EsdExprText.Canonical(node)),
                compiled = Compiled(EsdExprText.Parse(text, Catalog, Places[place], out var error), error),
                literals = EsdEdits.Literals(node).Select(l => string.Join('.', l.Path)),
                calls = EsdExpr.Calls(node).Select(c => c.FunctionId)
            });
        }
        Json("expressions.json", cases);

        var damaged = new List<object>();
        string[] special = ["A500D841000000A1", "A541000000", "A1", "", "4197A1", "41418BA1", "4180A1", "41414141414141418AA1", "4141414141414184A1", "5B5AB8A1", "A5410000A1"];
        foreach (var code in special.Select(System.Convert.FromHexString))
            damaged.Add(Damaged(code));
        for (int i = 0; i < 250; i++)
        {
            var code = EsdExpr.Encode(Expression(2));
            if (code.Length > 60)
                continue;
            if (Chance(0.3))
                code = code[..Random.Next(code.Length)];
            else
                code[Random.Next(code.Length)] = Chance() ? (byte)Random.Next(0x80, 0xC0) : (byte)Random.Next(256);
            damaged.Add(Damaged(code));
        }
        Json("damaged.json", damaged);
        object Damaged(byte[] code) => EsdExpr.Decode(code) is { } node ? new { code = Hex(code), again = Hex(EsdExpr.Encode(node)), text = EsdExprText.Format(node, Catalog) } : new { code = Hex(code) };
    }

    /// <summary>Hex, or the key of the error and its position</summary>
    private static string Compiled(EsdExprNode node, EsdParseError error) => node != null ? Hex(EsdExpr.Encode(node)) : $"{error.Message} {error.Position}";

    private void Texts()
    {
        Random = new Random(31);
        List<string> texts = [null, "", " ", "GetEventFlag(1234) == 1 && f57(0) != 1 || arg0 > 2.5f", "1 - -1", "1--1", "--1", "-(1)", "-x", "-", "- 5", "-\"a\"", "-2147483648", "2147483648", "-2147483649", "0x7FFFFFFF", "0x80000000", "0xffffffff", "-0x80000000",
            "0x100000000", "0xFFFFFFFFFFFFFFFF", "0xFFFFFFFFFFFFFFFE", "0x8000000000000000", "0x10000000000000000", "0x00000000000000000000001", "0x", "0xg", "0X1f", "1x", "00012", "9223372036854775807", "9223372036854775808",
            "1.", "1.f", ".5", ".5f", ".", "1..", "1.2.3", "1.2.3f", "1e5", "1e5f", "1e", "1ef", "1e+", "1e+5", "1E-5f", "1.e3", "1e400", "1e400f", "1e39f", "-1e400", "1e-400", "-1e-400f", "0.1f", "16777217f", "16777217.0f", "1.00000005960464477539062500001f", "1f5", "1f f", "1F", "1fx",
            "0.3", "123456789.123456789", "٣", "1٣", "a٣", "１", "\u00A01\u2003+\u30002\u2028", "1\u200B", "ä", "ä(", "\U00010400", "a\U00010400", "\U0001F600", "\"\U0001F600\" x", "\"\U0001F600\" +", "Ⅷ", "aⅧ", "\"\U0001F600\"\"", "1 $", "1 & 2", "1 | 2", "!1", "1 ! = 2", "1 = 2", "= 1",
            "\"\"", "\"a", "\"a\\", "\"a\\\"", "\"a\\\"b\"", "\"\\n\\r\\t\\\\\\x\"", "\"\\\U0001F600\"", "\"a\nb\"", "'a'", "\"a\" \"b\"",
            "arg0", "arg00", "arg007", "arg", "arg[", "arg[]", "arg[1", "arg[1)", "arg[arg1]", "arg [ 2 + 3 ]", "arg2147483647", "arg2147483648", "arg-1", "arg_1", "ARG0", "arg0(", "arg(1)", "r0", "r7", "r8", "r00", "R0", "r0(", "(r0 = 1)", "(r7=(r1=2))", "(r8 = 1)", "(r0 == 1)", "(r0 = )", "(r0 = 1", "((r0 = 1))", "r0 = 1", "(r0",
            "CallStatus", "CallDone", "CallStatus != CallDone", "callstatus", "CallStatus(", "CallDone()", "call", "call(1)", "call[", "call[1]", "call[1](", "call[1]()", "call[f1()](2, 3)", "call[1)(2)", "call[15](1)", "op8D(1)", "op9A(arg0)", "op8D", "op8D()", "op9A(1, 2)", "op9A 1", "opA6(1)",
            "f1", "f1()", "f1( )", "f1(1,)", "f1(,1)", "f1(1 2)", "f1(1", "f1(1,", "f1(1,2,3,4,5,6)", "f1(1,2,3,4,5,6,7)", "f1(1,2,3,4,5,6,7", "f1 (2)", "f()", "f-1()", "f2147483648()", "f2147483647()", "f99999999999999999999()", "f٣()", "fx()", "F1()",
            "GetEventFlag", "getEventFlag(1)", "Alpha(1)", "OldOnly(1)", "OldToo(1)", "Beta(Weapon, 1.0f)", "Gamma(Armor, 0.0)", "Beta((Weapon), Weapon)", "Beta(Weapon + 1, 1)", "Beta(1 + Weapon, 1)", "Beta(-Weapon, 1)", "Shared()", "Eta()", "Theta()", "Zeta()", "f12()", "arg0()", "Empty()", "名前１()", "Überprüfe()", "_x()", "Last()", "Replaced()", "Many(1, 2, Goods, Goods)",
            "Weapon", "Second", "Dup", "CallDone", "arg3", "r5", "f7", "Big", "Minus", "-Minus", "op9A", "r9", "fx", "Größe", "f99999999999999999999", "arg3000000000", "(Goods)", "((Goods)) + 1", "Goods + Goods", "f57(Goods, Goods)",
            "1 + 2 * 3 - 4 / 5", "1 < 2 == 3 > 4", "1 || 2 && 3 || 4", "(1 || 2) && 3", "1 + (2 + 3)", "1 * (2 + 3)", "1 +", "+ 1", "1 + + 2", "()", "(", ")", "(1", "1)", "(1]", "[1]", "1,2", ",", "1 <= 2 >= 3", "1<=-2", "1&&&2", "1===2", "1 != = 2"];
        for (int i = 0; i < 500; i++)
        {
            string[] parts = ["1", "-5", "63", "64", "0x1F", "0xFFFFFFFF", "0x", "1.5", "2.5f", ".5", "1.2.3", "1e5", "1e", "99999999999", "-", "+", "*", "/", "<", "<=", "==", "!=", "&&", "||", "=", "&", "(", "(", ")", ")", ")", "[", "]", "]", ",", ",",
                "arg0", "arg", "arg[", "r0", "r8", "(r3 = ", "CallStatus", "GetEventFlag(", "Alpha(", "Beta(", "Shared(", "f15(", "f99999999999(", "call[", "op9A(", "Weapon", "Dup", "Big", "\"a\"", "\"\U0001F600\"", "\"x", "ä", "\U0001F600", "\\", "\u00A0"];
            texts.Add(string.Join(Chance() ? " " : "", Many(3, 9, () => Any(parts))));
        }
        for (int i = 0; i < 500; i++)
        {
            // A character of a text that is right is changed, left out or added
            var text = EsdExprText.Format(Expression(3), Catalog);
            if (text.Length > 120 || text.Any(char.IsSurrogate))
                continue;
            var at = Random.Next(text.Length);
            var c = Any("()[],=+-*/<>&|!\"\\ 0159.xfre_".ToCharArray()).ToString();
            texts.Add(text[..at] + Any(new[] { c, "", c + text[at] }) + text[(at + 1)..]);
        }
        Json("texts.json", texts.Select(text =>
        {
            string For(EsdKindCatalog catalog, int place) => Compiled(EsdExprText.Parse(text, catalog, Places[place], out var error), error);
            var result = For(Catalog, 0);
            string Other(string other) => other == result ? null : other;
            return new { text = text ?? "", result, as_enum = Other(For(Catalog, 1)), without = Other(For(null, 1)) };
        }));
    }

    private void Edits()
    {
        Random = new Random(32);
        var cases = new List<object>();
        for (int i = 0; i < 220; i++)
        {
            var node = Expression(i % 4 + 1);
            var code = EsdExpr.Encode(node);
            var literals = EsdEdits.Literals(node).ToList();
            // Some paths lead nowhere
            var path = literals.Count > 0 && Chance(0.8) ? [.. Any(literals).Path] : Many(0, 3, () => Random.Next(3));
            if (Chance(0.2))
                path.Add(Random.Next(3));
            var at = EsdEdits.At(node, path);
            var text = "";
            switch (i % 4)
            {
                case 0:
                    // The same expression in which something may be changed
                    var changed = EsdExpr.Decode(code);
                    if (Chance(0.7) && path.Count > 0 && EsdEdits.At(changed, path.Take(path.Count - 1).ToList()) is { } parent && path[^1] < parent.Children.Count)
                        parent.Children[path[^1]] = Expression(1);
                    text = EsdExprText.Format(changed, Catalog);
                    cases.Add(new { edit = "recompile", code = Hex(code), text, result = EsdExprText.Recompile(code, text, Catalog, out var error) is { } bytes ? Hex(bytes) : $"{error.Message} {error.Position}" });
                    break;
                case 1:
                    var by = Expression(1);
                    cases.Add(new { edit = "replace", code = Hex(code), path, by = Hex(EsdExpr.Encode(by)), result = Hex(EsdExprText.ReplaceAt(code, path, by)) });
                    break;
                case 2:
                    long? number = Any(new long?[] { null, 0, 63, 64, -64, -65, int.MaxValue, int.MaxValue + 1L, int.MinValue, int.MinValue - 1L });
                    double? real = number == null && Chance(0.8) ? Any(Doubles) : null;
                    if (real is { } r && !double.IsFinite(r))
                        real = 0.1;
                    var words = number == null && real == null ? Any(Strings) : null;
                    cases.Add(new { edit = "set", code = Hex(code), path, number, real, words, result = Hex(EsdEdits.SetLiteral(code, path, number, real, words)) });
                    break;
                case 3:
                    var op = Any(new[] { 0x8C, 0x8E, 0x8F, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x98, 0x99 });
                    cases.Add(new { edit = "wrap", code = Hex(code), path, op, by = EsdExprText.WrapDefault((byte)op), result = at == null ? null : Hex(EsdExprText.ReplaceAt(code, path, EsdExprText.Wrap(at, (byte)op))) });
                    break;
            }
        }
        foreach (var text in new[] { "1", "0x40", "GetEventFlag(5)", "x" })
            foreach (var old in new[] { "", "82010000", "8201000000A1", "8240000000A1", "4F4585A6B7A1" })
                cases.Add(new { edit = "recompile", code = old, text, result = EsdExprText.Recompile(System.Convert.FromHexString(old), text, Catalog, out var error) is { } bytes ? Hex(bytes) : $"{error.Message} {error.Position}" });
        // Another operator, or another number of arguments, below marks
        foreach (var (old, text) in new[] { ("41418CA6A1", "1 + 1"), ("41418CA6A1", "1 - 1"), ("419AA6A1", "op8D(1)"), ("4F4585A6A1", "f15()"), ("4F4585A6A1", "f15(5, 5)"), ("4F4585A6A1", "f16(5)") })
            cases.Add(new { edit = "recompile", code = old, text, result = Hex(EsdExprText.Recompile(System.Convert.FromHexString(old), text, Catalog, out _)) });
        foreach (var path in new int[][] { [], [0] })
            cases.Add(new { edit = "replace", code = "4141A1", path, by = "42A1", result = Hex(EsdExprText.ReplaceAt([0x41, 0x41, 0xA1], path, EsdExprNode.Integer(2))) });
        foreach (var type in new[] { "int", "bool", "float", "string", "enum", "unknown", "Float" })
            cases.Add(new { edit = "default", text = type, result = Hex(EsdEdits.DefaultArg(type)) });
        foreach (var def in Catalog.Functions.Values)
            cases.Add(new { edit = "call", op = def.Id, result = Hex(EsdExpr.Encode(EsdExprText.NewCall(def, def.Id))) });
        Json("edits.json", cases);
    }

    #endregion

    #region Machines

    private void Machines()
    {
        Random = new Random(33);
        for (int i = 0; i < 9; i++)
        {
            var esd = NewEsd(i);
            var data = esd.Write();
            Fixtures.Bytes($"{Folder}/machines{i}.bin", data);
            esd = ESD.Read(data);
            // A file can't hold a transition to a state that isn't there, but an edit makes them
            foreach (var machine in esd.StateGroups.Values)
                machine.Remove(3);
            var numbers = new Dictionary<object, int>(ReferenceEqualityComparer.Instance);
            foreach (var state in esd.StateGroups.Values.SelectMany(m => m.Values))
            {
                foreach (var command in state.EntryCommands.Concat(state.WhileCommands).Concat(state.ExitCommands))
                    numbers.TryAdd(command, numbers.Count);
                state.Conditions.ForEach(Number);
            }
            void Number(ESD.Condition condition)
            {
                if (!numbers.TryAdd(condition, numbers.Count))
                    return;
                condition.PassCommands.ForEach(c => numbers.TryAdd(c, numbers.Count));
                condition.Subconditions.ForEach(Number);
            }
            string Hit(EsdSearchHit h)
            {
                var usage = h.CallArg >= 0 ? $"{(h.CallBank < 0 ? $"f{h.CallId}" : "arg")} {h.CallArg} {h.Role}" : h.Role == EsdRoleKind.Machine ? "call" : "test";
                return $"{h.Machine} {h.State} #{numbers[(object)h.Command ?? h.Condition]} {usage}";
            }
            string Problem(EsdProblem p) => $"{p.Machine} {p.State} #{numbers[p.Item]} {p.Kind}" + p.Kind switch
            {
                EsdProblemKind.Undecoded => "",
                EsdProblemKind.ArgCount => $" {p.Name} {p.Value} {p.Min} {p.Max}",
                _ => $" {p.Value}"
            };
            var finds =
                from value in new long[] { 0, 1, 5, 9, -1, 2000, 1L << 40 }
                from flags in new[] { false, true }
                select new { value, flags, hits = EsdSearch.Find(esd, value, "ER", Catalog, flags).Select(Hit) };
            Json($"machines{i}.json", new[]
            {
                new
                {
                    finds = finds.Append(new { value = 5L, flags = false, hits = EsdSearch.Find(esd, 5, "ER", null, false).Select(Hit) }),
                    calls = new long[] { 1, 5, 9, 77, 1L << 40 }.Select(target => EsdSearch.CallsTo(esd, target).Select(Hit)),
                    problems = EsdChecks.Run(esd, Catalog).Select(Problem),
                    without = EsdChecks.Run(esd, null).Select(Problem),
                    of_machine = EsdChecks.Machine(esd, 5, Catalog).Select(Problem),
                    of_missing_machine = EsdChecks.Machine(esd, 77, Catalog).Select(Problem),
                    transitions = esd.StateGroups.Select(m => new { machine = m.Key, to = new long[] { 0, 1, 2, 3, 40 }.Select(target => EsdChecks.TransitionsTo(m.Value, target)) })
                }
            });
        }
    }

    private ESD NewEsd(int size)
    {
        var esd = new ESD(true, 3);
        if (size == 0)
        {
            // Numbers that are an argument of a function, or only near one
            string[] tests = ["5", "arg5 == 5", "(r0 = 5)", "f15(5) == 5", "f15(op9A(5))", "f15(5 + 1)", "f57(f15(5), 5)", "call[5](1)", "call[1](5)", "call[5 + 1](5) + 5"];
            var codes = tests.Select(test => EsdExprText.Compile(test, Catalog, out _)).Append([0x4F, 0x45, 0xA6, 0xB7, 0x85, 0xA1]);
            esd.StateGroups[5] = new() { [0] = new() { Conditions = [.. codes.Select(code => new ESD.Condition { Evaluator = code })] } };
        }
        foreach (var id in new long[] { 5, 1, 9 }.Take((size + 2) / 3))
        {
            var machine = new Dictionary<long, ESD.State>();
            var conditions = new List<ESD.Condition>();
            esd.StateGroups[id] = machine;
            foreach (var state in new long[] { 2, 0, 1, 3 })
                machine[state] = new()
                {
                    EntryCommands = Many(0, 3, Command),
                    WhileCommands = Many(0, 1, Command),
                    ExitCommands = Many(0, 2, Command),
                    Conditions = Many(0, 3, () => Condition(conditions, 3))
                };
        }
        return esd;
    }

    private ESD.Condition Condition(List<ESD.Condition> others, int depth)
    {
        if (others.Count > 0 && Chance(0.3))
            return Any(others);
        var condition = new ESD.Condition
        {
            TargetState = Chance(0.7) ? Any(new long[] { 0, 1, 2, 3 }) : null,
            PassCommands = Many(0, 2, Command),
            Evaluator = Code(3)
        };
        if (depth > 0)
            condition.Subconditions = Many(0, 2, () => Condition(others, depth - 1));
        others.Add(condition);
        return condition;
    }

    private ESD.CommandCall Command() => Random.Next(8) switch
    {
        0 => new(6, Any(new[] { 1, 5, 9, 77 })),
        1 => new(7, -1, Code(1)),
        2 => new(Any(new[] { 5, 6 }), 1, Code(1)),
        _ => new(1, Any(Catalog.Commands.Keys.Where(k => k.Bank == 1)).Id, [.. Many(0, 3, () => Code(1))])
    };

    /// <summary>Mostly with values that are searched for</summary>
    private byte[] Code(int depth)
    {
        if (Chance(0.05))
            return Any(new byte[][] { [], [0x41], [0x41, 0x41, 0xA1] });
        if (Chance(0.3))
            return EsdExpr.Encode(Expression(depth));
        var value = EsdExprNode.Integer(Any(new[] { 0, 1, 5, 9, -1, 2000 }));
        if (Chance(0.2))
            value.Op = 0x82;
        if (Chance(0.2))
            value = new() { Kind = EsdExprKind.Unary, Op = 0xA6, Children = [value] };
        if (Chance(0.2) && depth > 1)
            value = new() { Kind = EsdExprKind.Call, Op = 0x85, Children = [EsdExprNode.Integer(15), value] };
        return EsdExpr.Encode(Chance(0.3) ? new() { Kind = EsdExprKind.Binary, Op = 0x95, Children = [value, EsdExprNode.Integer(1)] } : value);
    }

    #endregion

    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        DefaultIgnoreCondition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull
    };

    /// <summary>A list with a case on each line</summary>
    private void Json<T>(string name, IEnumerable<T> cases)
    {
        Fixtures.Bytes($"{Folder}/{name}", Encoding.UTF8.GetBytes($"[\n{string.Join(",\n", cases.Select(c => JsonSerializer.Serialize(c, Options)))}\n]\n"));
    }

    /// <summary>FNV-1a</summary>
    private static string Hash(string text) => Encoding.UTF8.GetBytes(text).Aggregate(0xCBF29CE484222325, (hash, b) => unchecked((hash ^ b) * 0x100000001B3)).ToString("X16");

    private static string Hex(byte[] data) => data == null ? null : System.Convert.ToHexString(data);

    private bool Chance(double chance = 0.5) => Random.NextDouble() < chance;

    private T Any<T>(IEnumerable<T> from) => from.ElementAt(Random.Next(from.Count()));

    private List<T> Many<T>(int min, int max, Func<T> make) => [.. Enumerable.Range(0, Random.Next(min, max + 1)).Select(_ => make())];
}
