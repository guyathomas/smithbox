using System.Reflection;
using System.Text;
using System.Text.Json;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.HavokEditor;
using StudioCore.Interface;
using StudioCore.Interface.CodeEditor;

namespace Smithbox.ParityApp.HavokScripts;

/// <summary>
/// The scripts that go with behaviors: what is found in their text, the names for the numbers of env and act, the check, the suggestions
/// and the explanations of words. The scripts are made up; the names and descriptions are the application's.
/// </summary>
public sealed class HavokScripts : IFixtureGenerator
{
    private const string Player = """
        -- The player
        SetTurnSpeed = nil
        GetSpEffectID = 1116
        AIMED = "W_Aim"

        -- Turns the character
        --- by an angle
        function SetTurnSpeed(speed)
            act(2004, speed)
        end
        function Update()
            local hand = 1
            if env(1116, 100) == TRUE or env(hand) then
                hkbFireEvent("W_Attack")
                hkbFireEvent('W_Attack') hkbFireEvent("W_Attack")
                act(3, "a \"quoted\" one", 'it''s')
            end
            local inner = function ()
                ai.env(1116) ai:act(3)
                env(99999, 1) env( 1116 , 1) env(1.5) env(0x10)
            end
            local function helper(a, b) return env(a, b) end
        end
        Table.Method = function(self) hkbFireEvent("W_Other") end
        function Table:Other() end
        function f12_local3() end
        act("特殊効果IDを取得", 5)
        """;

    private const string Official = """
        HasSpEffect = 12345
        AdjustedNow = 1
        function Update()
            if env("特殊効果IDを取得", 100) == 1 and env('AI行動タイプを取得') then
                env("イベントからのコマンドIDを取得", 1)
                env("イベントからのコマンドIDを取得", 2)
                env("なにもない", 2)
                env([[AI行動タイプを取得]])
                env("AI行動タイプ\を取得")
                x.env("AI行動タイプを取得")
            end
        end
        """;

    private static readonly (string Name, string Text)[] Texts =
    [
        ("player", Player), ("official", Official), ("empty", ""), ("no_calls", "x = 1\nfunction a() end"),
        ("lines", "function a()\nend\n\n  function b() 'x' end\nc=function() end\n\"x\"\n")
    ];

    private static readonly ProjectType[] Games = [ProjectType.ER, ProjectType.NR, ProjectType.SDT, ProjectType.DS3, ProjectType.DB_NT];

    private const string End = "\nglobal = {}\nfunction dummy() end\nglobal.__index = function(table, element) return dummy end\nsetmetatable(_G, global)\n";

    /// <summary>Scripts to check, each with the others that are loaded with it.</summary>
    private static readonly (string Name, string Text, (string, string)[] Companions)[] Checked =
    [
        ("passes", "GetSpEffectID = 1116\nTRUE = 1\nfunction Update()\n  if env(GetSpEffectID, 100) == TRUE then act(Unknown, 1) end\nend\nUnknown = 3" + End, []),
        ("syntax", "function Update()\n  x = = 1\nend", []),
        ("unfinished", "function Update()\n  x = 1\n", []),
        ("runtime", "x = 1\ny = nil + 1\n", []),
        ("runtime_call", "function f(a)\n  return a.b.c\nend\nf({})\n", []),
        ("endless", "while true do end", []),
        ("overwritten", "function SetTurnSpeed(a) act(2004, a) end\nSetTurnSpeed = 5\n  SetTurnSpeed = 2004\nSetTurnSpeed == 5" [..^18] + End, []),
        ("undefined", "function Update(hand)\n  env(GetSpEffectID, 1)\n  act(GetSpEffectID, 1)\n  env(hand, 1)\n  for id in pairs({}) do act(id) end\n  for i = 1, 2 do act(i) end\n  local a, b = 1, 2\n  env(a) act(b)\n  act(Text, 1) act(Yes) x.act(No) act(Update)\nend\nText = \"a\"\nYes = true" + End, []),
        ("game_names", "T = {}\nT[HKB_STATE_A] = 1\nT[HKB_STATE_B] = 2\nif T[HKB_STATE_A] == 2 then error('the same') end" + End, []),
        ("many_game_names", string.Join("\n", Enumerable.Range(10, 14).Select(i => $"T{i} = {{ [NAME_{i}] = 1 }}")) + End, []),
        ("companions", "T = { [FALSE] = 1 }\nfunction b() return a() end\nb()" + End, [("first.hks", "FALSE = 0\nfunction a() return 1 end" + End)]),
        ("broken_companion", "x = 1" + End, [("broken.hks", "function ("), ("stops.hks", "y = nil + 1"), ("worse.hks", "end")]),
        ("engine", "V = hkVector4.new(1, 2, 3)\nW = V:Cross(V):Normalize()\nQ = hkbGetBoneLocalSpace(1):rotation()\nhkbSetVariable('a', hkbGetVariable('b') + env(1) )\nif hkbIsNodeActive('x') or hkbIsBoneValid(1) then error('no') end\nif hkbGetHandleEventName(1) ~= '' then error('no') end\nM = math.mod(5, 3) + math.pow(2, 3) + table.getn({ 1, 2 }) + unpack({ 1 })" + End, []),
        ("made_up", "function f1_local2() end\nf1_local2 = 3\nfunction Real() end\nReal, Other = Real, 1" + End, [])
    ];

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        fixtures.Json("scripts/texts.json", Texts.Select(t => Describe(t.Name, t.Text)).ToArray());
        fixtures.Json("scripts/annotated.json", Games.SelectMany(g => Texts.Select(t => Annotated(g, t.Name, t.Text))).ToArray());
        fixtures.Json("scripts/checks.json", Checked.Select(Check).ToArray());
        fixtures.Json("scripts/suggestions.json", Games.Select(Suggestions).ToArray());
        fixtures.Json("scripts/hovers.json", Games.Select(Hovers).ToArray());
        fixtures.Json("scripts/files.json", Files(fixtures).ToArray());
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokScripts).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Directory.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.GetFullPath("Assets"));
    }

    private static HavokScript Load(string name, string text)
    {
        var script = new HavokScript { Path = $"/action/script/{name}.hks", Name = $"{name}.hks" };
        script.Load(LuaBytes(text));
        return script;
    }

    private static byte[] LuaBytes(string text) => StudioCore.Editors.LuaEditor.LuaLexer.ShiftJis.GetBytes(text);

    private static object Describe(string name, string text)
    {
        var script = Load(name, text);
        return new
        {
            Name = name,
            Text = text,
            Functions = script.Functions.Select(f => new object[] { f.Name, f.Line }).ToArray(),
            In = Enumerable.Range(0, script.Lines.Length + 1).Select(script.FunctionAt).ToArray(),
            Literals = script.LiteralNames.Order(StringComparer.Ordinal).ToDictionary(l => l, l => script.LinesOf(l)),
            Definitions = script.Functions.Select(f => f.Name).Distinct().ToDictionary(f => f, script.DefinitionOf)
        };
    }

    private static object Annotated(ProjectType game, string name, string text)
    {
        var names = HavokScriptAnnotations.For(game);
        var applied = names.Apply(text);
        var official = names.ReplaceOfficialNames(text, out var count);
        return new
        {
            Game = game.ToString(),
            Name = name,
            Applied = ReferenceEquals(applied, text) ? null : applied,
            Official = count == 0 ? null : official,
            Count = count,
            Counted = names.CountOfficialNames(text)
        };
    }

    private static object Check((string Name, string Text, (string, string)[] Companions) of)
    {
        var result = HavokScriptCheck.Run(of.Text, of.Name + ".hks", of.Companions);
        return new
        {
            of.Name,
            of.Text,
            Companions = of.Companions.Select(c => new[] { c.Item1, c.Item2 }).ToArray(),
            Problems = result.Problems.Select(p => new object[] { p.Severity.ToString(), p.Line, p.Message }).ToArray(),
            result.Functions,
            result.Names
        };
    }

    private static CodeDocument Document(string text)
    {
        var document = new CodeDocument();
        document.SetText(text);
        return document;
    }

    private static object Suggestions(ProjectType game)
    {
        var script = Load("player", Player);
        var document = Document(Player);
        object[] At(int separate, string line)
        {
            document.SetText(Player + "\n" + line);
            var context = new CodeCompletionContext(document, document.LineCount - 1, line.Length, line.Length, line.Length, "", '\0', null, false);
            return HavokCompletionSource.Suggest(context, game, [script], null)
                .Select(i => new[] { i.Label, i.Kind.ToString(), i.Detail, i.InsertText }).ToArray<object>();
        }
        return new { Game = game.ToString(), All = At(0, "x = "), Env = At(1, "x = env( ").Length, Act = At(2, "act(").Length };
    }

    private static object Hovers(ProjectType game)
    {
        var names = HavokScriptAnnotations.For(game);
        var script = Load("player", Player);
        var words = new List<(string Before, string Word, bool IsString)>
        {
            ("", "env", false), ("x.", "env", false), ("x:", "act", false), ("", "hkbFireEvent", false), ("", "hkbGetHandleEventName", false),
            ("", "hkVector4", false), ("", "nothing", false), ("  ", "SetTurnSpeed", false), ("", "Update", false), ("", "Table.Method", false),
            ("env( ", "Unknown99999", false), ("env(", "\"なにもない\"", true), ("x = ", "\"a\"", true), ("env(", "\"", true)
        };
        foreach (var (entries, call, suffix) in new[] { (names.EnvEntries, "env", "_Env"), (names.ActEntries, "act", "_Act") })
        {
            var all = entries.ToList();
            foreach (var e in all.Where(e => e.Name != null).Where((e, i) => i % 23 == 0 || e.Handled == false && i % 11 == 0))
            {
                words.Add(("", e.Name, false));
                words.Add(($"if {call}( ", e.Name, false));
                words.Add(("act(", e.Name + suffix, false));
            }
            foreach (var e in all.Where(e => !string.IsNullOrEmpty(e.Official)).Where((e, i) => i % 29 == 0))
                words.Add(($"{call}(", $"\"{e.Official}\"", true));
        }
        return new
        {
            Game = game.ToString(),
            Words = words.Select(w =>
            {
                var document = Document(w.Before + w.Word + ")");
                var hit = new CodeWordHit(new(0, w.Before.Length), new(0, w.Before.Length + w.Word.Length), w.Word,
                    w.IsString ? CodeTokenKind.String : CodeTokenKind.Default);
                var doc = HavokHoverDocs.For(hit, document, game, [script]);
                return new
                {
                    w.Before,
                    w.Word,
                    w.IsString,
                    Hover = doc == null ? null : new
                    {
                        doc.Signature,
                        Description = doc.Description ?? "",
                        Params = doc.Params.Select(p => p.Name).ToArray(),
                        Returns = doc.Returns ?? "",
                        doc.Notes
                    }
                };
            }).ToArray()
        };
    }

    /// <summary>Files as they are read, edited and saved: with other line ends, compressed, and as bytecode.</summary>
    private static IEnumerable<object> Files(Fixtures fixtures)
    {
        var text = LuaBytes("a = 1\r\nb = \"特殊\"\r\n");
        yield return File("text", text, "c = 2\n");
        yield return File("text_kept", text, null);
        yield return File("dcx", DCX.Compress(text, DCX.Type.DCX_DFLT_11000_44_9), "c = 2\n");
        yield return File("unencodable", text, "a = 1\nb = \"한\"");
        var compiled = JsonDocument.Parse(System.IO.File.ReadAllText(Path.Join(fixtures.Directory, "..", "..", "..", "sb-lua", "tests", "fixtures", "luadec_hks", "scripts.json")));
        foreach (var name in new[] { "update", "calls", "strings" })
        {
            var script = compiled.RootElement.EnumerateArray().First(s => s.GetProperty("Name").GetString() == name);
            // These fixtures leave out the zeros between the header and the main function
            var data = script.GetProperty("Bytecode").GetBytesFromBase64();
            yield return File(name, [.. data[..12], .. new byte[0xEE - 12], .. data[12..]], null);
        }
        yield return File("damaged", [0x1B, 0x4C, 0x75, 0x61, 0x51, 0], null);
    }

    private static object File(string name, byte[] data, string edited)
    {
        var script = new HavokScript { Path = $"/{name}.hks", Name = $"{name}.hks" };
        script.Load(data, HavokScriptAnnotations.For(ProjectType.ER));
        var read = script.Text;
        if (edited != null)
            script.Commit(edited);
        return new
        {
            Name = name,
            Data = Convert.ToBase64String(data),
            script.IsText,
            script.IsAnnotated,
            script.Error,
            Text = script.Error == null ? read : null,
            Edited = edited,
            Problem = script.Error == null ? script.SaveProblem() : null,
            Saved = script.Error == null && script.SaveProblem() == null ? Convert.ToBase64String(DcxLess(script.ToBytes())) : null
        };
    }

    private static byte[] DcxLess(byte[] data) => DCX.Is(data) ? DCX.Decompress(data).ToArray() : data;
}
