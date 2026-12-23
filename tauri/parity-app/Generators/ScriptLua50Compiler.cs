using LuaCompiler;
using LuaCompiler.Compilers;
using System.Text;

namespace Smithbox.Parity.ScriptLua50Compiler;

/// <summary>
/// Lua source with the bytecode or the error message that Lua 5.0.2 gives for it, through LuaCompiler. That calls
/// lua502.dll, so it only runs as a Windows x64 program: on Windows with -c Release-win, or elsewhere published for
/// win-x64 and started with Wine (tauri/docs/formats/lua50-compiler.md has the commands).
/// </summary>
public sealed class ScriptLua50Compiler : IFixtureGenerator
{
    private const string DefaultChunk = "@100000_battle.lua";

    /// <summary>Longer bytecode is only stored as its length and hash</summary>
    private const int MaxStored = 280;

    private Encoding ShiftJis;
    private readonly MemoryStream Bytecode = new();
    private readonly Dictionary<string, List<object>> Groups = new();

    public string Crate => "sb-lua";

    public void Generate(Fixtures fixtures)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        // As LuaLexer.ShiftJis in the application
        ShiftJis = Encoding.GetEncoding("shift_jis", EncoderFallback.ExceptionFallback, DecoderFallback.ReplacementFallback);

        AddAll("statements", Statements);
        AddAll("expressions", Expressions);
        // Which of two operators comes first, for all of them
        Add("expressions", [(string.Concat(Operators.SelectMany(a => Operators, (a, b) => $"x=a {a} b {b} c ")), 1)]);
        Add("expressions", [(string.Concat(Operators.Select(o => $"x=-a {o} b x=not a {o} b x=a {o} -b x=a {o} not b ")), 1)]);
        AddAll("tables", Tables);
        AddAll("functions", Functions);
        AddAll("lines", Lines);
        AddAll("numbers", Numbers.Select(n => $"x = {n}"));
        AddAll("errors", Errors);
        AddLimits();
        AddBytes();
        AddNames();
        AddAll("japanese", Japanese);
        foreach (var script in Scripts)
        {
            var text = script.ReplaceLineEndings("\n");
            Add("scripts", [(text, 1)]);
            Add("scripts", [(text.ReplaceLineEndings("\r\n"), 1)]);
            // Cut short, as while it is being written
            for (var i = 1; i < 4; i++)
                Add("scripts", [(text[..(text.Length * i / 4)], 1)]);
        }

        fixtures.Json("lua50_compiler/cases.json", Groups);
        fixtures.Bytes("lua50_compiler/bytecode.bin", Bytecode.ToArray());
    }

    private void AddAll(string group, IEnumerable<string> sources)
    {
        foreach (var source in sources)
            Add(group, [(source.ReplaceLineEndings("\n"), 1)]);
    }

    /// <summary>
    /// A source is made of parts that are repeated, where "$" stands for the number of the repetition. In the fixture the
    /// count comes before the part, if it isn't 1. With <paramref name="latin1"/>, the characters are bytes; without, the text
    /// is Shift JIS, as in the application.
    /// </summary>
    private void Add(string group, (string Text, int Count)[] parts, string chunk = DefaultChunk, bool latin1 = false)
    {
        var source = new StringBuilder();
        foreach (var (text, count) in parts)
        {
            for (var i = 0; i < count; i++)
                source.Append(count == 1 ? text : text.Replace("$", i.ToString()));
        }

        var entry = new Dictionary<string, object>();
        if (parts is [(var single, 1)])
            entry["source"] = single;
        else
            entry["parts"] = parts.SelectMany(p => p.Count == 1 ? new object[] { p.Text } : [p.Count, p.Text]);
        if (chunk != DefaultChunk)
            entry["chunk"] = chunk;
        if (latin1)
            entry["latin1"] = true;

        try
        {
            var code = new Lua50Compiler().CompileSource(source.ToString(), latin1 ? Encoding.Latin1 : ShiftJis, chunk);
            entry["length"] = code.Length;
            if (code.Length <= MaxStored)
                Bytecode.Write(code);
            else
                entry["hash"] = Hash(code);
        }
        catch (CompileException e)
        {
            entry["error"] = e.Message;
        }

        if (!Groups.TryGetValue(group, out var cases))
            Groups[group] = cases = new List<object>();
        cases.Add(entry);
    }

    /// <summary>64-bit FNV-1a</summary>
    private static string Hash(byte[] data)
    {
        var hash = 0xCBF29CE484222325;
        foreach (var b in data)
            hash = unchecked((hash ^ b) * 0x100000001B3);
        return hash.ToString("x16");
    }

    private static readonly string[] Statements =
    [
        "", ";", "return", "return;", "x = 1", "x = 1; y = 2;", "x, y = 1, 2", "x, y = y, x", "x, y, z = 1", "x, y = 1, 2, 3", "x, y = f()",
        "x, y, z = 1, f()", "local a, b x, b[a], a = 1, 2, 3", "local a, b x, a[b], a, b = 1, 2", "x = f(), 1", "x, y = f(), g(), h()", "a.b, a[1], a.b.c = 1, 2, 3", "a.b.c.d = a.b.c", "a[b][c] = d[e][f]",
        "local a", "local a, b, c", "local a = 1", "local a, b = 1", "local a, b, c = 1, f()", "local a, b = f(), 2, 3", "local a, b = nil",
        "local a = nil local b local c, d", "local a; a = nil; local b; b = nil, 1", "local a local b = a a = b b = 1 a = b + 1",
        // Neighbouring registers become nil in one instruction, but only if they join and no jump goes in between
        "local a = 1 local b a = nil", "local a, b, c a = nil c = nil x = b", "local a, b, c, d = 1, 2, 3, 4 a = nil c = nil", "local a, b, c = 1, 2, 3 b = nil a = nil c = nil",
        "local a, b, c = 1, 2, 3 a = nil b = nil local d, e", "local a, b, c do local d end a, b = nil", "local a if x then a = nil end local b",
        "local a = a local a = a a = a", "local t, i = {}, 1 t.x, i, t[i], t = i, t, 2, 3", "local a, b = {}, {} a[b], b, a = 1, 2, 3",
        "local a = {} a.x, a.y, a = 1, 2", "local i = {} i, i[i], i.x, i = 1", "f()", "f{}", "f''", "f[[x]]", "f(1)(2)(3)", "f{1}{2}", "a.b.c()", "a:b()",
        "a:b(1, 2)", "a:b''", "a:b{c = 1}", "a.b:c(d):e(f)", "(f)()", "(f())()", "(a.b):c()", "('x'):rep(2)", "local s = 'x' s:rep(2)",
        "f(g())", "f(1, g())", "f(g(), 1)", "f((g()))", "f(nil, true, false)", "f(a.b, a[1], a:b())", "f(function() end)",
        "do end", "do local a = 1 end local b = 2", "do local a do local b end local c end", "do return end", "do x = 1 end y = 2",
        "if a then end", "if a then x = 1 end", "if a then x = 1 else x = 2 end", "if a then else end", "if a then x = 1 elseif b then x = 2 end",
        "if a then x = 1 elseif b then x = 2 elseif c then x = 3 else x = 4 end", "if nil then x = 1 end", "if false then x = 1 else x = 2 end",
        "if true then x = 1 else x = 2 end", "if 1 then x = 1 end", "if 'a' then x = 1 end", "if not a then x = 1 end", "if not not a then x = 1 end",
        "if a == b then x = 1 end", "if not (a == b) then x = 1 end", "if a and b then x = 1 end", "if a or b then x = 1 end",
        "if a and b or c then x = 1 end", "if (a or b) and (c or d) then x = 1 else x = 2 end", "if not (a and b or not c) then x = 1 end",
        "if a < b and b <= c or c > d and d >= a then x = 1 end", "local a, b if a and not b then x = a end", "if f() then return end",
        "if a then return 1 elseif b then return 2 else return 3 end", "if a then if b then x = 1 end else if c then x = 2 end end",
        "if (function() return a end)() then x = 1 end", "if a and nil then x = 1 end", "if a or true then x = 1 end", "if nil or a then x = 1 end",
        "while a do end", "while a do x = 1 end", "while true do end", "while 1 do break end", "while nil do x = 1 end", "while false do end",
        "while a and b do x = 1 end", "while a or b do x = 1 end", "while a < 10 do a = a + 1 end", "while not a do a = f() end",
        "while a do if b then break end x = 1 end", "while a do while b do if c then break end end break end", "while a do local b = a break end",
        "while f(a, 1) do g() end", "while a do local b = function() return a end if b then break end end",
        "while (a or b) and c == d do do break end end", "while a do local x f = function() x = 1 end end", "while a ~= nil do a = a.next end",
        "while a and b and c do if x and y then x = 1 end end", "while a or b or c do x = d and y and z end", "while (a or b or c) and d do x = a or b or c or d end",
        "repeat until a", "repeat x = 1 until x == 2", "repeat local a = f() until b", "repeat break until a", "repeat until true", "repeat until nil",
        "repeat until false", "repeat if a then break end until b and c", "repeat local a f = function() return a end until x",
        "repeat until not (a or b)", "repeat repeat until a until b", "repeat do local a f = function() return a end break end until x",
        "for i = 1, 2 do end", "for i = 1, 2, 3 do end", "for i = a, b, c do f(i) end", "for i = 10, 1, -1 do local j = i end",
        "for i = f(), g(), h() do break end", "for i = 1, 2 do for j = i, 3 do x = i + j end end", "for i = 1, 2 do g = function() return i end end",
        "for i = 1, 2 do local j g = function() j = i end if j then break end end", "local i = 5 for i = i, i + 1, i + 2 do x = i end x = i",
        "for i = nil, 1 do end", "for i = 1, a == b do end", "for i = 1, a and b do end",
        "for k in f do end", "for k, v in pairs(t) do end", "for k, v in t do x = k y = v end", "for a, b, c, d in f, s, i do g(a, b, c, d) end",
        "for k in next, t do break end", "for k, v in next, t, nil do local a = v end", "for k in a, b, c, d do end", "for k, v in f(), g() do end",
        "for k, v in pairs(t) do for i = 1, v do if i == k then break end end end", "for l in io.lines() do g = function() return l end end",
        "for k, v in pairs(t) do g = function() return k, v end if v then break end end",
        "function f() end", "function f(a) end", "function f(a, b, ...) end", "function f(...) return arg end", "function a.b() end",
        "function a.b.c() end", "function a:b() return self end", "function a.b.c:d(e) self.e = e end", "local function f() return f() end",
        "local f = function() return f() end", "local a function a.b() end function a:c() end function a() end",
        "return 1", "return 1, 2, 3", "return a", "return nil", "return f()", "return f(), 1", "return 1, f()", "return (f())", "return a:b()",
        "return a.b", "local a return a", "local a, b return b, a", "local a, b return a, b", "return a and b", "return not a", "return a == b",
        "return {f()}", "return function() end", "return f() == 1", "return 'a' .. f()", "local a, b return b", "do local a return a end",
    ];

    private static readonly string[] Operators = ["+", "-", "*", "/", "^", "..", "~=", "==", "<", "<=", ">", ">=", "and", "or"];

    private static readonly string[] Expressions =
    [
        "x = nil", "x = true", "x = false", "x = 1", "x = 'a'", "x = [[a]]", "x = a", "x = (a)", "x = ((1))", "x = {}", "x = function() end",
        "x = a + b", "x = a - b", "x = a * b", "x = a / b", "x = a ^ b", "x = a .. b", "x = a == b", "x = a ~= b", "x = a < b", "x = a <= b",
        "x = a > b", "x = a >= b", "x = a and b", "x = a or b", "x = not a", "x = -a",
        "x = 1 + 2", "x = 1 - a", "x = a * 1", "x = 'a' .. 'b'", "x = 1 == 2", "x = a ~= 1", "x = 1 < a", "x = a <= 1", "x = 1 > a", "x = a >= 1",
        "x = a == nil", "x = nil == a", "x = a ~= nil", "x = nil + nil", "x = a == true", "x = false ~= a", "x = 'a' == a",
        "x = 1 and 2", "x = 1 or 2", "x = nil and 1", "x = nil or 1", "x = false or a", "x = true and a", "x = true or a", "x = false and a",
        "x = a and 1", "x = a or 1", "x = a and nil", "x = a or nil", "x = a and true", "x = a or false", "x = a == b and c", "x = a == b or c",
        "x = a and b == c", "x = a or b == c", "x = a and b and c", "x = a or b or c", "x = a and b or c", "x = a or b and c", "x = (a or b) and c",
        "x = a == b and c == d", "x = a == b or c == d", "x = not (a == b)", "x = not (a and b)", "x = not (a or b)", "x = not a and not b",
        "x = not nil", "x = not false", "x = not true", "x = not 1", "x = not 'a'", "x = not not a", "x = not not nil", "x = not (a < b) == c",
        "x = (a and b) .. c", "x = (a == b) .. c", "x = (a or b) + (c or d)", "x = (a and b) == (c and d)", "x = ((a or b) or c) and d",
        "x = -1", "x = - -1", "x = -(-1)", "x = -'a'", "x = -nil", "x = -true", "x = -(a == b)", "x = -(a or b)", "x = -a.b", "x = -f()", "x = -0",
        "x = 0 - 0 + -0", "x = - 0 y = 0", "x = not -a", "x = -(not a)", "x = - 2 ^ 2", "x = -a ^ b", "x = a ^ -b", "x = a ^ -b ^ c",
        "x = a + b + c", "x = a + (b + c)", "x = a - b - c", "x = a * b + c * d", "x = a + b * c - d / e", "x = (a + b) * (c - d)",
        "x = a ^ b ^ c", "x = (a ^ b) ^ c", "x = a .. b .. c .. d", "x = (a .. b) .. c", "x = a .. (b .. c)", "x = a .. b + c .. d",
        "x = 1 .. 2", "x = a .. 1 .. 'b'", "x = a + b == c * d", "x = a .. b == c .. d", "x = a < b == true", "x = a == b == c", "x = a < b < c",
        "x = a and b < c or d", "x = a + 1 < b - 1 and c .. d ~= e or not f", "x = a - -b", "x = a - -1", "x = 2 * -a + 3",
        "x = a.b", "x = a.b.c", "x = a['b']", "x = a[1]", "x = a[b]", "x = a[b.c]", "x = a[b].c[d]", "x = a[b + 1]", "x = a[nil]", "x = a[true]",
        "x = a[b and c]", "x = a[b == c]", "x = a[f()]", "x = f().a", "x = f()[1]", "x = f()()", "x = (f())", "x = (a).b", "x = ('a').b",
        "x = ({}).a", "x = (function() end)()", "x = f'a'.b", "x = f{1}[1]", "x = a:b().c", "x = a:b():c()", "x = a.b(c).d(e)",
        "x = f(a, b, c)", "x = f(a + 1, b * 2)", "x = f(a and b, c or d)", "x = f(a == b)", "x = f(...)", "x = f(g(h(1)))", "x = f(a, g(b), h(c))",
        "local a, b, c x = a + b x = a + 1 x = a .. b x = a == b x = a < 1 x = a and b x = a or b x = not a x = -a x = a.b x = a[b] x = a:b(c)",
        "local a, b, c a = b + c a = a + 1 a = b .. c a = b == c a = b and c a = b or c a = not b a = -b a = b.c a = b[c] a = b:c() a = b()",
        "local a, b, c = 1, 2, 3 a = b a = a a = (b) a = nil a = true a = {} a = 'x' a = 1 a = a and a a = a or a a = not a",
        "local a, b a = a and b or a b = b or 1 a = b and a == b a = (a or b) == 1 a = a == b or b",
        "local a, b local c, d = a and b, a or b local e = a == b local f, g = not a, a < b and b",
        "local a, b x = a and (b or 1) y = (a and b) and 1 z = not (a or b) or a w = (not a) == b",
        "x = 'a' y = \"a\" z = [[a]] a.a = 'a'", "x = 1 y = 1.0 z = 1e0 w = 10e-1", "x = 0 y = -0", "x = -0 y = 0 z = 1 w = -1",
        "x = nil == nil y = a[nil] z = nil .. nil", "x = 1 < 2 == 2 > 1", "x = a.b == a.c and a.b or a.c",
        "x = '\\a\\b\\f\\n\\r\\t\\v\\\\\\\"\\'\\?\\q'", "x = '\\0' y = '\\00' z = '\\000' w = '\\0001'", "x = '\\1\\12\\123\\1234\\255'",
        "x = 'a\\\nb'", "x = \"'\" y = '\"'", "x = [[a[[b]]c]]", "x = [[\na\n]]", "x = [[\n\na]]", "x = [[ [ ] ]]", "x = [[a]b]]", "x = [[\\n]]",
        "x = [[]]", "x = ''", "x = [[a[b]c]]", "x = [[[a]]", "x = [[[[a]]]]", "x = a--[[b]]+c", "x = a --[[ [[b]] ]] + c",
    ];

    private static readonly string[] Tables =
    [
        "x = {}", "x = {;}", "x = {1}", "x = {1,}", "x = {1;}", "x = {1, 2, 3}", "x = {1; 2, 3;}", "x = {; 1}", "x = {a}", "x = {a, b}", "x = {a = 1}",
        "x = {a = 1, b = 2}", "x = {a = b, c = d.e}", "x = {[1] = 2}", "x = {['a'] = 1}", "x = {[a] = b}", "x = {[nil] = nil}", "x = {[a == b] = c == d}",
        "x = {[a and b] = c or d}", "x = {1, a = 2, 3, [4] = 5, 6}", "x = {f()}", "x = {f(), 1}", "x = {1, f()}", "x = {(f())}", "x = {f(), a = 1}",
        "x = {f(), nil}", "x = {a = f()}", "x = {{}, {{}}, {1, {2}}}", "x = {a = {b = {c = 1}}}", "x = {a.b, a[1], a:b()}", "x = {nil, true, false}",
        "x = {function() end, a = function() return 1 end}", "x = {a and b, a or b, not a, a == b}", "x = {-1, - a, 'a' .. b}", "x = {a, b = b, c}",
        "local a, b = 1, 2 local t = {a, b, a = a, [b] = b, [a] = a.b}", "local t = {} t[1], t[2] = {1}, {2}", "f{1, 2}{a = 1}", "x = {x = x}.x",
        "return {1, 2, f()}", "return {a = 1}, {b = 2}", "x = {[1] = 1; [2] = 2; 3; n = 4}", "x = #", "x = {a = 1, 2, f(), g = f()}",
        "x = {f(a), f(a, b), f{}}", "x = {'a', \"b\", [[c]], 1.5}",
    ];

    private static readonly string[] Functions =
    [
        "local a function f() return a end", "local a function f() a = 1 end", "local a, b function f() return b, a, b end",
        "local a function f() return function() return a end end", "local a function f() local b return function() return a, b end end",
        "local a function f() a = a + 1 return function() a = a + 1 return a end end", "local a, a function f() return a end",
        "function f(a, b) return function() return b end end", "function f(...) return function() return arg end end",
        "function a:b() return function() return self end end", "local arg function f(...) return arg.n end", "function f(arg, ...) return arg end",
        "function f(self) end function a:b(self) return self end", "function a:b(...) return self, arg end", "function f(a, a) return a end",
        "do local a function f() return a end end do local a function g() return a end end", "local a do local b f = function() return a, b end end",
        "do local a f = function() return a end end x = 1", "do local a do f = function() return a end end end", "local a f(function() return a end)",
        "local function f(n) if n == 0 then return 1 end return n * f(n - 1) end", "local f, g function f() return g() end function g() return f() end",
        "local a, b, c f = function() return c end g = function() return b, a end", "local a f = function() local a = a return a end",
        "f = function(a) local b = a a = b return a end", "x = {f = function(a) return a end, function() end}", "return function(...) return ... end",
        "function f() function g() function h() end end end", "function f() return function() return function() return x end end end",
        "local a = function() return a end", "local function a() return a end", "for i = 1, 3 do local a t[i] = function() a = i return a end end",
        "while x do local a f = function() return a end if a then break end local b end", "repeat local a local f = function() return a end until a",
        "local a repeat local b f = function() return a + b end if b then return b end until a", "function f() return f() end",
        "function f() local a = g() return a end", "function f() if a then return end return b end", "function f() while a do return end end",
        "function f() do return end end", "function f(a, b, c) a, b, c = c, b, a end", "function f() local arg return arg end",
        "local a, b, c, d function f() local e = d return function() return a, e, b end end",
    ];

    // Which line an instruction is given, and which line an error is in
    private static readonly string[] Lines =
    [
        "\n\nx = 1\n\n", "x\n=\n1", "f(\n1,\n2\n)", "f(\n)\n", "x = a\n+\nb", "x = a +\nb *\nc", "x = {\n1,\n2,\na = 3\n}", "x = {\n}\ny = {\n1\n}",
        "if a\nthen\nx = 1\nelseif\nb\nthen\nx = 2\nelse\nx = 3\nend", "while\na\ndo\nx = 1\nend", "while a and\nb do\nx = 1\ny = 2\nend\nz = 3",
        "repeat\nx = 1\nuntil\na", "for i = 1,\n2\ndo\nx = i\nend", "for\nk,\nv\nin\npairs(t)\ndo\nx = k\nend", "function f(\na,\nb)\nreturn a\nend\nx = 1",
        "x = function\n(a)\nend", "f(function\n\n(a) return a end)", "local function f\n(a)\nend\nx = 1", "function f\n(a)\nend\nx = 1",
        "local function f()\nend\nlocal\nfunction\ng()\nend", "x = function()\n\nend\n", "function\na\n.\nb()\nend", "function a:b()\n\nreturn\nself\nend",
        "return\na,\nb", "return\nf()", "a\n.\nb = 1", "a\n:\nb()", "a\n[\n1\n] = 2", "x = '\\\n'\ny = 1", "x = [[\n\n]]\ny = 1", "-- a\n-- b\nx = 1",
        "--[[ a\nb ]] x = 1", "--[[a\nb]]--[[c\nd]]x = 1\n--[a\ny = 2", "x = 1 -- a", "x = 1 --", "--", "--[", "--[[]]", "--[[]]x = 1", "--\nx = 1",
        "# a\nx = 1", "#", "#\n", "#x = 1", "# a", "\n# a", "x = 1\n#", " #", "f\n()", "a = b\n(c)()", "a = b;\n(c)()", "f(a)\n(b)", "x = f\n'a'", "x = f\n{}",
        "a.b\n()", "f(\na", "\n\n\nx = = 1", "if a then\n\n\nx = 1", "do\nx = (1\n", "x = {\n\n1", "function f()\n\n\n", "x = 'a\n'", "x = \"a\n",
        "x = [[a\n\n", "--[[\n\n", "local a = 1\nlocal b\n\nfunction f()\nlocal c = a\nb = c\nend",
        "x = f(a,\nb) + g(c,\nd)", "local x =\nnot\na", "local x = -\na", "x = a\nand\nb\nor\nc",
    ];

    private static readonly string[] Numbers =
    [
        "0", "1", "10", "007", "0.5", ".5", "5.", "00.500", "3.14159265358979", "3.14159265358979323846264338327950288", "1e3", "1E3", "1e+3", "1e-3",
        "1.5e3", ".5e3", "5.e3", "1e03", "1e0", "0e0", "0e5", "0e99999999999999999999", "1e308", "1e309", "1.7976931348623157e308",
        "1.7976931348623158e308", "1.7976931348623159e308", "1e99999999999999999999", "1e-99999999999999999999", "2.2250738585072014e-308",
        "2.2250738585072011e-308", "4.9406564584124654e-324", "2.4703282292062327e-324", "2.4703282292062328e-324", "1e-324", "9007199254740992",
        "9007199254740993", "9007199254740993.0000000000000001", "9007199254740995", "123456789012345678901234567890", "4294967295", "2147483648", "0.1",
        "0.2", "0.3", "1e23", "8.5", "100000.0", "0.1000000000000000055511151231257827",
        // Halfway between two numbers: the C runtime rounds some of these up instead of to the even one
        "31909950893850.158203125", "319099508938501582.03125e-4", "31909950893850.15820312500000001", "31909950893850.158203124999999", "33187258138621.009765625",
        "35184372088832.05078125", "35184372088832.16015625", "35184372088832.17578125", "17592186044416.001953125", "17592186044416.005859375", "17592186044417.001953125", "54823505775419.61328125", "54823505775419.00390625", "47944751729444.5195312500",
        "8796093022208.0009765625", "140737488355329.0078125",
        // As long as those, but not halfway
        "31909950893850.161000001", "51909950893850.18000001",
        "0x10", "0x", "1x", "1a", "1.5.5", "1..5", "1...5", "1.", "1.5.", "1e", "1e+", "1e-", "1ee3", "1e3e3", "1e3.5", ".5.5", "..5", "...5", ".", ".e3", "5.e",
        "1_000", "1f", "inf", "nan", "1#INF", "1.#INF", "0b1", "1e3x", "3 4",
    ];

    private static readonly string[] Errors =
    [
        "x = \"a", "x = 'a", "x = 'a\\", "x = 'a\\\n", "x = \"a\nb\"", "x = 'abc\\n\\065\n", "x = [[a", "x = [[a]", "x = [[a [[b]]", "--[[a", "--[[a]", "--[[a[[b]]",
        "x = '\\256'", "x = 'abc\\999'", "x = '\\300", "x = 1..2", "x = 12..", "x = 1.e", "x = .5e+x",
        "x", "x y", "x = ", "x = 1 = 2", "x.", "x.1", "x.y", "x:", "x:y", "x:y = 1", "x[1", "x[1 = 2", "x[] = 1", "x[1]", "x.y.z z", "f(1", "f(1,", "f(,1)", "f(1 2)", "f(1;2)",
        "(x)", "(x) = 1", "(x.y) = 1", "(f()) = 1", "(x", "()", "f() = 1", "f(), x = 1", "x, f() = 1", "x, 1 = 1", "x, (y) = 1, 2", "x, y", "x,", "1", "1 = x", "'a'", "'a'()", "'a' = 1",
        "\"a b\" x", "nil", "nil = 1", "true()", "not a", "-a", "{}", "{} = 1", "a + b", "a and b", "+", "=", "== 1", "...", "..", ".", ",", ")", "]", "}", "&", "x = &", "x = %y", "x != 1", "x = a ! b", "@", "`", "x = $",
        "x = a b", "x = a +", "x = + a", "x = a + * b", "x = a == = b", "x = a =< b", "x = a ~ b", "x = not", "x = -", "x = a and", "x = and", "x = (a", "x = (a b)", "x = a)", "x = ()", "x = a[", "x = a:b", "x = a:b.c", "x = a:1()", "x = a..", "x = a...b",
        "x = {", "x = {1", "x = {1 2}", "x = {1,,2}", "x = {,}", "x = {a = }", "x = {a = 1 b = 2}", "x = {[1]}", "x = {[1] 2}", "x = {[1 = 2}", "x = {1 = 2}", "x = {'a' = 1}", "x = {a.b = 1}", "x = {a = 1", "x = {a", "x = {a,", "x = {[a", "x = {;;}", "x = {)", "x = {a 'b\n", "x = {a --[[",
        "if", "if a", "if a x = 1 end", "if a then", "if a then x = 1", "if then end", "if a then else", "if a then else elseif b then end", "if a then else else end", "if a then elseif then end", "if a then elseif b end", "if a then x = 1 until", "if a = b then end", "if a then end end", "if\na\nthen\nx = 1", "if a then\nx = 1\nelse\nx = 2\n",
        "while", "while a", "while a x = 1 end", "while a do", "while do end", "while a do\n\n", "while a do until b", "while a then end",
        "repeat", "repeat x = 1", "repeat x = 1 end", "repeat\nx = 1\n", "repeat until", "repeat x = 1 until", "repeat\nend",
        "for", "for i", "for i do end", "for i = 1 do end", "for i = 1", "for i = 1, 2", "for i = 1, 2 x = 1 end", "for i = 1, 2, 3, 4 do end", "for i = , 2 do end", "for i = 1, 2 do", "for i = 1, 2 do\n\n", "for 1 = 1, 2 do end", "for i, 1 in f do end", "for i, j do end", "for i, j = 1, 2 do end", "for in f do end", "for i in do end", "for i in f end", "for i in f do", "for i.j = 1, 2 do end", "for i in f\ndo\n\n", "for 'a'", "for i 'a'",
        "function", "function f", "function f(", "function f(a", "function f(a,", "function f(a,)", "function f(,a)", "function f(a b)", "function f(..., a) end", "function f(1) end", "function f() ", "function f()\n\n", "function f(a.b) end", "function () end", "function 1() end", "function f.1() end", "function f:g.h() end", "function f:g:h() end", "function f[1]() end", "function f:() end", "function f end", "x = function", "x = function f() end", "x = function() end end", "f(function() )", "f(function()\nx = 1\n)", "function f() until end", "function f('a') end", "function f(a, 'a') end",
        "local", "local 1", "local a.b = 1", "local a =", "local a, = 1", "local a,", "local a b", "local 'a'", "local function", "local function 1() end", "local function a.b() end", "local function f", "local = 1", "local end", "local a = 1 = 2", "local a, b = 1,",
        "return return", "return 1 2", "return 1,", "return x = 1", "return 1 x = 2", "return; x = 1", "do return 1 x = 2 end", "return end", "return )",
        "break", "do break end", "if a then break end", "function f() break end", "while a do function f() break end end", "while a do break x = 1 end", "while a do end break", "for i = 1, 2 do break; break end", "break 'a'",
        "end", "do", "do\n\n", "do end end", "until a", "else", "elseif a then", "then", "in", "x = end", "end = 1", "goto a", "x = 1 end", "do do end", "do\ndo\nend",
        "x.y = = 'abc'", "x = 'a' 'b'", "x = 1 1", "x = 1.50 a", "x = a 1.50e10", "x = [[a]] [[b c]]", "x = 1 [[b\nc]]", "x 'a' = 1", "x = 'a\\065\\n' = 'b\\066\\n'",
        "x = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa b c",
    ];

    /// <summary>What Lua limits, a little below and above it</summary>
    private void AddLimits()
    {
        void Add(params (string Text, int Count)[] parts) => this.Add("limits", parts);

        foreach (var n in new[] { 1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 96, 97 })
        {
            Add(("x = {", 1), ("a,", n), ("}", 1));
            Add(("x = {", 1), ("a,", n), ("f()}", 1));
            Add(("x = {", 1), ("k$ = a,", n), ("}", 1));
            Add(("x = {", 1), ("[a] = 1,", n), ("}", 1));
        }
        // Sizes that a table can only be given roughly
        foreach (var n in new[] { 100, 255, 256, 257, 1000, 5000 })
            Add(("x = {", 1), ("$,k$ = $,", n), ("}", 1));

        // Constants that an operand still reaches, and those it doesn't: the 263rd is the first
        foreach (var n in new[] { 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 300 })
        {
            Add(("x = {", 1), ("$.5,", n), ("} x = a + 1000 y = a == nil x = 2000 .. a a.b = 3000 a[4000] = nil z = a.c a:d()", 1));
            Add(("local t = {", 1), ("$.5,", n), ("} t = t[1000] + 2000 t.a = t.b t = t < 3000 t[nil] = nil", 1));
        }
        Add(("x = {", 1), ("$.5,", 300), ("} x = 0.5 + 299.5 y = - 260.5 z = - 1 function f() return x + 1 end", 1));

        foreach (var n in new[] { 199, 200, 201 })
        {
            Add(("local a$ ", n));
            Add(("local b", 1), (", a$", n - 1));
            Add(("local b, c", 1), (", a$", n - 5), (" for i = 1, 2 do end for k in f do end", 1));
            Add(("for b in f do", 1), (" local a$", n - 3), (" end", 1));
        }
        foreach (var n in new[] { 99, 100, 101 })
        {
            Add(("function f(b", 1), (", a$", n - 1), (") return a1 end", 1));
            Add(("function f(b", 1), (", a$", n - 1), (", ...) return arg end", 1));
            Add(("function a:f(b", 1), (", a$", n - 1), (") return self end", 1));
        }
        foreach (var n in new[] { 31, 32, 33 })
        {
            Add(("local b", 1), (", a$", n - 1), (" function f() x = b", 1), (" x = a$", n - 1), (" end", 1));
            Add(("local b", 1), (", a$", n - 1), (" function f() x = b", 1), (" x = a$", n - 1), (" function g() x = a1 end end", 1));
        }

        // Digits and exponents that the C runtime still takes into account, and those it doesn't
        foreach (var n in new[] { 750, 751, 752 })
            Add(("x = 9007199254740993.", 1), ("0", n), ("1", 1));
        foreach (var n in new[] { 5199, 5200, 5201 })
        {
            Add(("x = 0.", 1), ("0", n - 1), ($"1e{n}", 1));
            Add(("x = 1", 1), ("0", n), ($"e-{n}", 1));
        }

        // Registers
        foreach (var n in new[] { 246, 247, 248, 249, 250 })
        {
            Add(("f(a", 1), (", a", n - 1), (")", 1));
            Add(("return a", 1), (", a", n - 1));
            Add(("x", 1), (", x", n - 1), (" = 1", 1));
            Add(("x", 1), (", x", n - 1), (" = f()", 1));
            Add(("a.b", 1), (", a.b", n - 1), (" = 1", 1));
        }
        Add(("x", 1), (", x", 5000), (" = 1", 1));
        Add(("local a, b, c a.x", 1), (", a.x, b, b[a], c", 40), (", x = 1", 1));

        // Nesting
        foreach (var n in new[] { 66, 67, 99, 100, 198, 199, 200, 201 })
        {
            Add(("x = ", 1), ("(", n), ("1", 1), (")", n));
            Add(("x = ", 1), ("{", n), ("}", n));
            Add(("x = ", 1), ("-", 1), (" -", n), (" a", 1));
            Add(("x = a", 1), (" .. a", n));
            Add(("x = a", 1), (" ^ a", n));
            Add(("do ", n), ("end ", n));
            Add(("x = ", 1), ("f(", n), ("1", 1), (")", n));
            Add(("x = ", 1), ("a[", n), ("1", 1), ("]", n));
            Add(("function f() ", n), ("end ", n));
            Add(("return ", 1), ("function() return ", n), ("1", 1), (" end", n));
            Add(("while a do ", n), ("break ", 1), ("end ", n));
            Add(("local a ", 1), ("function f() ", n), ("a = 1 ", 1), ("end ", n));
        }
        Add(("if a then ", 150), ("x = 1 ", 1), ("else end ", 150));
        Add(("x = a", 1), (" + a", 1000));

        // The code of a condition of `while`
        foreach (var n in new[] { 23, 24, 25, 26, 32, 33, 34 })
        {
            Add(("while a", 1), (" and b == $", n), (" do x = 1 end", 1));
            Add(("while a", 1), (" or b$", n), (" do x = 1 end", 1));
        }
        // 97 to 102 instructions, of which 100 are allowed
        foreach (var n in new[] { 47, 48, 49 })
        {
            Add(("while a", 1), (" + b$", n), (" do x = 1 end", 1));
            Add(("while - a", 1), (" + b$", n), (" do x = 1 end", 1));
        }

        // Jumps to one place, and jumps over a lot of code
        Add(("if a then x = 0 ", 1), ("elseif a == $ then x = $ ", 400), ("else x = nil end", 1));
        Add(("while a do ", 1), ("if b == $ then break end ", 400), ("end", 1));
        Add(("x = a", 1), (" and b$", 400), (" or c", 1));
        // Operators in a row aren't nested, except for those that start at the right
        foreach (var o in new[] { "or", "==", "+", "/", "^", ".." })
            Add(("x = a", 1), ($" {o} b", 220));
        // The code of a loop's condition is moved in between, or each jump starts the list anew
        Add(("while a do ", 1), ("if b then break end while c or d == $ do x = $ end ", 60), ("end", 1));
        Add(("if a then ", 1), ("elseif b then while c and d do end ", 60), ("end", 1));
        Add(("if a then ", 1), ("elseif false and b == c then if false then x = $ end ", 60), ("else x = 1 end", 1));
        foreach (var n in new[] { 65534, 65535, 65536 })
        {
            Add(("if a then ", 1), ("x = y ", n), ("end", 1));
            Add(("while a do ", 1), ("x = y ", n), ("end", 1));
            Add(("for i = 1, 2 do ", 1), ("x = y ", n), ("end", 1));
        }

        // Constants, items and functions of one function
        foreach (var n in new[] { 262143, 262144 })
        {
            Add(("x = 1 ", 1), ("y = $.5 ", n - 3));
            Add(("x = {", 1), ("a,", n + 1), ("}", 1));
            Add(("x = function() end ", n));
        }
    }

    /// <summary>What isn't text, or not only</summary>
    private void AddBytes()
    {
        void Add(string source) => this.Add("bytes", [(source, 1)], latin1: true);

        // Those above 0x7F are letters, white space or control characters in some code page, but not to the DLL
        int[] characters = [.. Enumerable.Range(0, 0x82), 0x85, 0x9F, 0xA0, 0xAA, 0xB2, 0xB5, 0xC0, 0xDF, 0xE0, 0xF7, 0xFE, 0xFF];
        foreach (var c in characters)
        {
            // Starts as bytecode does (see below)
            if (c != 0x1B)
                Add($"{(char)c}");
            if (!char.IsAsciiLetterOrDigit((char)c))
                Add($"x{(char)c}= 1");
            if (!char.IsAsciiDigit((char)c))
                Add($"x = \"\\{(char)c}\"");
        }
        var all = string.Concat(Enumerable.Range(0, 256).Where(i => i is not ('\n' or '"' or '\\')).Select(i => (char)i));
        Add($"x = \"{all}\"");
        Add($"x = [[{all.Replace("]", "")}\n]]");
        Add($"x = 1 --{all}\ny = 2");
        Add($"--[[{all.Replace("[", "")}]] y = 2");

        foreach (var source in new[]
        {
            "x = 'a\0b' y = 'a' z = 'a\0b' w = 'a\0c'", "x = 'a\0b' 'c'", "x = 'c' 'a\0b'", "x = 'a\0b\n", "x = [[a\0b]] [[\0]]", "x = '\0\\999'", "x\0= 1", "\0", "x = 1\0",
            "x = 1\r\ny = 2\r\n", "x = 1\ry = 2\r", "x = 1\n\ry = 2\n\r", "x = [[\r\na\r\nb]]", "x = [[\ra]]", "x = 'a\\\r\nb'", "x = 'a\\\rb'", "x = 'a\rb'", "x = 'a\r\n", "--a\ry = 2", "--a\r\ny = 2",
            "#a\r\nx = 1", "#a\rx = 1", "f\r()", "f\r\n()", "x = = 1\r\n", "\r\n\r\n = 1", "\x0B\x0C\t x = 1", "\xEF\xBB\xBFx = 1", "\xFF\xFEx = 1", "x\xA0= 1", "x = 1\x1A", "x = '\x1A'", "x = \x1BLua",
        })
        {
            Add(source);
        }

        // Not bytecode, though it starts with an escape character: Lua goes by the first byte
        Add("\x1B");
        Add("\x1BLu");
        Add("\x1Bx = 1");
        Add("\x1BLux");
    }

    /// <summary>The chunk's name in the bytecode and in messages</summary>
    private void AddNames()
    {
        string[] names =
        [
            "@", "@a", "@a.lua", "@W:\\a\\b.lua", "@a\nb.lua", "@a\0b", "=", "=stdin", "=a\nb", "", "a", "x = ", "x = \ny = 1", "\nx", "a\0b", "@@", "=@", "==",
            .. new[] { 62, 63, 64, 72, 73, 74, 79, 80, 81, 200 }.SelectMany(n => new[] { "@", "=", "" }.Select(p => p + new string('a', n - 1) + "b")),
            new string('a', 62) + "\nb", new string('a', 64) + "\nb",
        ];
        foreach (var name in names)
        {
            if (name.Length < 70)
                Add("names", [("x = 1", 1)], name);
            Add("names", [("x = ", 1)], name);
        }
        // Taken for bytecode, which has its own rule for names
        foreach (var name in new[] { "=a", "a", "\u001Ba", "" })
            Add("names", [("\x1B", 1)], name);
        // Only 1000 bytes of a message are read
        foreach (var n in new[] { 959, 960, 2000 })
            Add("names", [("x ", 1), ("a", n)]);
        Add("names", [("x = 1 \"", 1), ("a", 2000), ("\"", 1)]);
        Add("names", [("x = 1 '", 1), ("攻", 600), ("'", 1)]);
        Add("names", [("x = 1 'a", 1), ("攻", 600), ("'", 1)]);
        Add("names", [("x =", 1)], "@430000_敵の行動.lua");
        Add("names", [("x =", 1)], "@" + string.Concat(Enumerable.Repeat("敵の行動", 20)) + ".lua");
        Add("names", [("x =", 1)], "@a" + string.Concat(Enumerable.Repeat("敵の行動", 20)) + ".lua");
    }

    private static readonly string[] Japanese =
    [
        "x = \"攻撃\"", "x = '待機' y = [[移動]] z = \"待機\"", "-- 敵との距離\nx = 1", "--[[ 行動\n選択 ]] x = 1", "x = 'ｱｲｳ' y = 'ＡＢＣ' z = '①㈱'",
        "攻撃 = 1", "x = 攻撃", "x = a.攻撃", "x 攻撃", "ｱ = 1", "x = 1 攻撃", "f(\"攻撃\" 1)", "x = \"攻撃\" \"待機\"", "x = \"攻撃\n",
        // Second bytes that are a backslash, brackets or quotes to Lua
        "x = \"ソ\"", "x = \"表示\"", "x = \"能力\"", "x = \"十\"", "x = \"可能\"", "x = [[ソ表能]]", "-- 能", "--[[ 能 ]] x = 1", "x = \"能\\\"", "x = \"表\\\\示\"", "x = \"ソ\\n\"",
        "x = [[ー]]", "x = [[ゼ]] y = [[ャ]]", "x = [[ーー]]", "--[[ ーー ]] x = 1", "x = 'ポ' y = 'ミ'", "x = \"ソ\n",
    ];

    // Written for this test, in the style of the games' AI scripts
    private static readonly string[] Scripts =
    [
        """
        --------------------------------------------------
        --	飛竜の戦闘
        --	説明: 距離と体力で行動を選ぶ
        --------------------------------------------------
        REGISTER_GOAL(GOAL_TestDragon_990010_Battle, "TestDragonBattle")
        REGISTER_GOAL_NO_UPDATE(GOAL_TestDragon_990010_Battle, true)

        function TestDragon990010Battle_Activate(ai, goal)
            local actPerArr = {}
            local actFuncArr = {}
            local defFuncParamTbl = {}
            Common_Clear_Param(actPerArr, actFuncArr, defFuncParamTbl)

            local targetDist = ai:GetDist(TARGET_ENE_0)
            local hprate = ai:GetHpRate(TARGET_SELF)
            local fate = ai:GetRandam_Int(1, 100)
            local isFlying = ai:HasSpecialEffectId(TARGET_SELF, 5400)

            if isFlying then
                actPerArr[10] = 100
            elseif targetDist >= 20 then
                actPerArr[1] = 60
                actPerArr[2] = 40
                actPerArr[3] = 0
            elseif targetDist >= 10 and hprate > 0.5 then
                actPerArr[1] = 20
                actPerArr[2] = 30
                actPerArr[3] = 50
            elseif targetDist >= 5 or (hprate <= 0.3 and not ai:IsFinishTimer(0)) then
                actPerArr[3] = 35
                actPerArr[4] = 65
            else
                if fate <= 30 then
                    actPerArr[4] = 100
                elseif fate <= 60 and ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_B, 120) then
                    actPerArr[5] = 100
                else
                    actPerArr[6] = 100
                end
            end

            actFuncArr[1] = REGIST_FUNC(ai, goal, TestDragon990010_Act01)
            actFuncArr[2] = REGIST_FUNC(ai, goal, TestDragon990010_Act02)
            local atkAfterFunc = REGIST_FUNC(ai, goal, TestDragon990010_ActAfter_AdjustSpace, defFuncParamTbl[1])
            Common_Battle_Activate(ai, goal, actPerArr, actFuncArr, atkAfterFunc, defFuncParamTbl)
        end

        -- 突進
        function TestDragon990010_Act01(ai, goal, paramTbl)
            local fate = ai:GetRandam_Int(1, 100)
            local approachDist = 6.5 - ai:GetMapHitRadius(TARGET_SELF)
            local dashDist = approachDist + 2
            local odds_Guard = 0
            Approach_Act(ai, goal, approachDist, dashDist, odds_Guard, 3)
            goal:AddSubGoal(GOAL_COMMON_ComboAttackTunableSpin, 5, 3000, TARGET_ENE_0, DIST_Middle, 0, 90)
            if fate <= 50 then
                goal:AddSubGoal(GOAL_COMMON_ComboRepeat, 5, 3001, TARGET_ENE_0, DIST_Middle, 0)
            end
            goal:AddSubGoal(GOAL_COMMON_ComboFinal, 5, 3002, TARGET_ENE_0, DIST_Middle, 0)
            GetWellSpace_Odds = 100
            return GetWellSpace_Odds
        end

        -- 炎を吐く
        TestDragon990010_Act02 = function(ai, goal, paramTbl)
            local targetDist = ai:GetDist(TARGET_ENE_0)
            if targetDist < 4 then
                goal:AddSubGoal(GOAL_COMMON_SidewayMove, 3, TARGET_ENE_0, ai:GetRandam_Int(0, 1), ai:GetRandam_Int(30, 45), true, true, -1)
            end
            goal:AddSubGoal(GOAL_COMMON_AttackTunableSpin, 10, 3010, TARGET_ENE_0, 999, 0, 0, 0, 0):SetTargetRange(0, -99, 99)
            ai:SetTimer(0, 12.5)
            GetWellSpace_Odds = 0
            return GetWellSpace_Odds
        end

        function TestDragon990010Battle_Update(ai, goal)
            return GOAL_RESULT_Continue
        end

        function TestDragon990010Battle_Terminate(ai, goal)
        end

        function TestDragon990010Battle_Interupt(ai, goal)
            if ai:IsLadderAct(TARGET_SELF) then
                return false
            end
            if ai:IsInterupt(INTERUPT_Damaged) and ai:GetHpRate(TARGET_SELF) <= 0.25 and ai:GetNumber(0) == 0 then
                ai:SetNumber(0, 1)
                goal:ClearSubGoal()
                goal:AddSubGoal(GOAL_COMMON_Attack, 5, 3020, TARGET_NONE, DIST_None, 0)
                return true
            end
            return false
        end
        """,
        """
        -- 汎用関数
        local DEBUG = false
        local Names = { [0] = "なし", "近い", "普通", "遠い"; n = 3, default = "不明" }
        AI_TABLE = AI_TABLE or {}

        local function Clamp(value, min, max)
            if value < min then return min elseif value > max then return max end
            return value
        end

        function AI_TABLE.new(name, ...)
            local self = { name = name or "名無し", count = arg.n, args = arg }
            function self:get(i) return self.args[Clamp(i, 1, self.count)] end
            self.update = function(dt)
                self.time = (self.time or 0) + dt
                return self.time >= 10 and self or nil
            end
            return self
        end

        function AI_TABLE:Choose(weights, random)
            local total, result = 0
            for i, w in ipairs(weights) do total = total + w end
            local at = random * total
            for i = 1, table.getn(weights) do
                at = at - weights[i]
                if at <= 0 then
                    result = i
                    break
                end
            end
            while not result and total ~= 0 do
                total = total - 1
                if total < 5 then break end
            end
            repeat
                local done = result ~= nil or self.count == 0
                if DEBUG then print("選択: " .. (Names[result or 0] or Names.default) .. " / " .. total, done) end
            until done or -total ^ 2 < 0
            return result, total
        end

        for key, value in pairs({ a = 1, b = 2, [3] = "c" }) do
            AI_TABLE[key] = AI_TABLE[key] ~= value and value
        end
        return AI_TABLE
        """,
    ];
}
