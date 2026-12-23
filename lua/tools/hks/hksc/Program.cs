// hksc <lua dir> <hks dir> <seed>: compiles every *.lua with options from the seed and the file's position
// hksc list <file.hks>: its instructions
using Smithbox.Parity.ScriptLuadecHks;
if (args[0] == "list")
{
    List(args[1]);
    return 0;
}
if (args[0] == "fixtures")
{
    // hksc fixtures <dir>: the files that the repository's generator decompiles, to find those that never end
    foreach (var d in new[] { "scripts", "random", "damaged" })
        Directory.CreateDirectory(Path.Join(args[1], d));
    var scripts = new List<byte[]>();
    var method = typeof(ScriptLuadecHks).GetMethod("Scripts", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static);
    foreach (var script in (System.Collections.IEnumerable)method.Invoke(null, null))
    {
        var bytes = (byte[])script.GetType().GetProperty("Bytecode").GetValue(script);
        File.WriteAllBytes(Path.Join(args[1], "scripts", script.GetType().GetProperty("Name").GetValue(script) + ".hks"), bytes);
        scripts.Add(bytes);
    }
    var random = new Random(3);
    for (var i = 0; i < 120; i++)
        File.WriteAllBytes(Path.Join(args[1], "random", $"{i:0000}.hks"), RandomInstructions.File(random, i));
    uint state = 1;
    int Below(int count)
    {
        state = state * 1664525 + 1013904223;
        return (int)((ulong)state * (uint)count >> 32);
    }
    for (var i = 0; i < 2000; i++)
    {
        var data = scripts[Below(scripts.Count)].ToArray();
        if (Below(40) == 0)
            data = data[..Below(data.Length)];
        for (var n = Below(3); n >= 0 && data.Length > HksFunction.Start; n--)
        {
            var at = HksFunction.Start + Below(data.Length - HksFunction.Start);
            data[at] = Below(3) == 0 ? (byte)Below(256) : (byte)(data[at] ^ 1 << Below(8));
        }
        File.WriteAllBytes(Path.Join(args[1], "damaged", $"{i:0000}.hks"), data);
    }
    return 0;
}
Directory.CreateDirectory(args[1]);
var files = Directory.GetFiles(args[0], "*.lua").OrderBy(f => f, StringComparer.Ordinal).ToArray();
var seed = int.Parse(args[2]);
var failed = 0;
var fixedOptions = args.Length > 3;
Parallel.For(0, files.Length, new ParallelOptions { MaxDegreeOfParallelism = 2 }, i =>
{
    var options = fixedOptions ? new HksOptions() : HksOptions.FromSeed(seed * 100003 + i);
    try
    {
        var data = HksCompiler.Compile(File.ReadAllBytes(files[i]), options).ToFile(options.IsDouble, options.HasDebugInfo);
        File.WriteAllBytes(Path.Join(args[1], Path.GetFileNameWithoutExtension(files[i]) + ".hks"), data);
    }
    catch (FormatException e)
    {
        if (Interlocked.Increment(ref failed) < 10)
            Console.WriteLine($"{files[i]}: {e.Message}");
    }
});
Console.WriteLine($"{files.Length - failed} compiled, {failed} failed");
return 0;

void List(string path)
{
    var file = new LuaDecompilerCore.LuaFile(new LuaDecompilerCore.Utilities.BinaryReaderEx(false, new MemoryStream(File.ReadAllBytes(path))));
    Walk(file.MainFunction);
    void Walk(LuaDecompilerCore.LuaFile.Function f)
    {
        Console.WriteLine($"function {f.FunctionId} params {f.NumParams} constants {string.Join(", ", f.Constants.Select((c, i) => $"{i}:{c}"))}");
        Console.WriteLine($"  locals {string.Join(", ", f.Locals.Select(l => $"{l.Name} {l.Start}-{l.End}"))}");
        for (var i = 0; i < f.Bytecode.Length / 4; i++)
        {
            var x = System.Buffers.Binary.BinaryPrimitives.ReadUInt32BigEndian(f.Bytecode.AsSpan(i * 4));
            var (a, b, c, bx) = (x & 0xFF, x >> 17 & 0xFF, x >> 8 & 0x1FF, (int)(x >> 8 & 0x1FFFF));
            Console.WriteLine($"  {i,4} {(HksOp)(x >> 25),-12} {a} {b} {(c >= 256 ? $"K{c - 256}" : c)}   bx {bx} to {i + 1 + bx - 65535}");
        }
        foreach (var c in f.ChildFunctions) Walk(c);
    }
}
