// oracle <in dir> <out pack> [--ir] [--timeout <ms>] [--stack <MB>] [--functions] [--coverage]
// Decompiles every file of a folder with the C# decompiler, as LuaDecompile.ToText does, and appends the results to a
// pack. Run it again (run.sh does) after a crash or a hang: it goes on after the file that did it.
// Pack entry: name, kind, text, count of IR dumps, (pass name, IR)*. Strings are i32 length + UTF-8.
// Kinds: T text, E the decompiler's error message without its stack trace, R LuaFile couldn't be read, V not the
// version asked for, X exception while printing, H didn't end in time, C the process died (stack overflow).
using System.Diagnostics;
using System.Globalization;
using System.Text;
using LuaDecompilerCore;
using LuaDecompilerCore.LanguageDecompilers;
using LuaDecompilerCore.Utilities;

CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
var inDir = args[0];
var outPack = args[1];
var ir = args.Contains("--ir");
var functions = args.Contains("--functions");
int Option(string name, int fallback) =>
    Array.IndexOf(args, name) is var at and >= 0 ? int.Parse(args[at + 1]) : fallback;
var timeout = Option("--timeout", 20000);
var stack = Option("--stack", 16);

var done = new HashSet<string>();
if (File.Exists(outPack))
{
    using var r = new BinaryReader(File.OpenRead(outPack));
    string Str() => Encoding.UTF8.GetString(r.ReadBytes(r.ReadInt32()));
    void Skip() { var n = r.ReadInt32(); r.BaseStream.Position += n; }
    while (r.BaseStream.Position < r.BaseStream.Length)
    {
        done.Add(Str());
        r.ReadByte();
        Skip();
        for (var n = r.ReadInt32(); n > 0; n--)
        {
            Skip();
            Skip();
        }
    }
}

using var pack = new FileStream(outPack, FileMode.Append);
var stopped = false;
void Write(string name, char kind, string text, PassIrResult[] irs)
{
    var w = new BinaryWriter(new MemoryStream());
    void Str(string s) { var b = Encoding.UTF8.GetBytes(s); w.Write(b.Length); w.Write(b); }
    Str(name);
    w.Write((byte)kind);
    Str(text);
    w.Write(irs.Length);
    foreach (var i in irs) { Str(i.Pass); Str(i.Ir); }
    w.Flush();
    lock (pack)
    {
        if (stopped)
            return;
        ((MemoryStream)w.BaseStream).WriteTo(pack);
        pack.Flush();
        stopped = kind == 'H';
    }
}

var marker = outPack + ".current";
if (File.Exists(marker))
{
    var crashed = File.ReadAllText(marker);
    File.Delete(marker);
    if (crashed.Length > 0 && done.Add(crashed))
        Write(crashed, 'C', "", []);
}

string? current = null;
var clock = Stopwatch.StartNew();
long started = 0;
var finished = false;
var times = args.Contains("--times") ? new StringBuilder() : null;
var worker = new Thread(() =>
{
    foreach (var f in Directory.GetFiles(inDir).OrderBy(x => x, StringComparer.Ordinal))
    {
        var name = Path.GetFileName(f);
        if (!done.Add(name))
            continue;
        File.WriteAllText(marker, name);
        AppContext.SetData("file", name);
        Interlocked.Exchange(ref started, clock.ElapsedMilliseconds);
        Volatile.Write(ref current, name);
        var data = File.ReadAllBytes(f);
        var sw = Stopwatch.StartNew();
        var (kind, text, irs) = Decompile(data);
        times?.AppendLine($"{name}\t{sw.Elapsed.TotalMilliseconds:F2}");
        Volatile.Write(ref current, null);
        Write(name, kind, text, irs);
    }
    File.Delete(marker);
    Volatile.Write(ref finished, true);
}, stack * 1024 * 1024);
worker.Start();
while (!worker.Join(100))
{
    if (Volatile.Read(ref current) is { } name && clock.ElapsedMilliseconds - Interlocked.Read(ref started) > timeout)
    {
        Write(name, 'H', "", []);
        File.Delete(marker);
        Environment.Exit(3);
    }
}
if (times != null)
    File.WriteAllText(outPack + ".times", times.ToString());
return 0;

(char, string, PassIrResult[]) Decompile(byte[] data)
{
    LuaFile lua;
    try
    {
        lua = new LuaFile(new BinaryReaderEx(false, new MemoryStream(data)));
    }
    catch (Exception e)
    {
        return ('R', e.Message, []);
    }
    if (functions)
        return Functions(lua);
    var main = new LuaDecompilerCore.IR.Function(lua.MainFunction.FunctionId);
    var options = new DecompilationOptions { CatchPassExceptions = true };
    if (ir)
        options.DumpIrPasses = new HashSet<string> { "all" };
    try
    {
        var result = new LuaDecompiler(options).DecompileLuaFunction(
            new HksDecompiler(), main, lua.MainFunction);
        if (result.DecompiledSource != null)
            return ('T', result.DecompiledSource.Replace("\r\n", "\n"), result.IrResults);
        var message = result.ErrorMessage ?? "";
        var trace = message.LastIndexOf("\n\n   at ", StringComparison.Ordinal);
        return ('E', trace < 0 ? message : message[..trace], result.IrResults);
    }
    catch (Exception e)
    {
        return ('X', e.Message, []);
    }
}

// Each function on its own, with the IR of a dump holding its text or message
(char, string, PassIrResult[]) Functions(LuaFile lua)
{
    var all = new List<LuaFile.Function>();
    void Walk(LuaFile.Function f) { all.Add(f); foreach (var c in f.ChildFunctions) Walk(c); }
    Walk(lua.MainFunction);
    var results = all.Select(f =>
    {
        // As a caller has to do it for functions that set up-values
        var main = new LuaDecompilerCore.IR.Function(f.FunctionId) { UpValueCount = f.FunctionId == 0 ? 0 : f.UpValuesCount };
        try
        {
            var result = new LuaDecompiler(new DecompilationOptions { CatchPassExceptions = true })
                .DecompileLuaFunction(new HksDecompiler(), main, f);
            var message = result.ErrorMessage ?? "";
            var trace = message.LastIndexOf("\n\n   at ", StringComparison.Ordinal);
            return new PassIrResult($"{f.FunctionId}",
                result.DecompiledSource?.Replace("\r\n", "\n") ?? (trace < 0 ? message : message[..trace]));
        }
        catch (Exception e)
        {
            return new PassIrResult($"{f.FunctionId}", "X " + e.Message);
        }
    });
    return ('F', "", results.ToArray());
}
