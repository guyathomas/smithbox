// host <in.pack> <out.pack> [first] : compiles every program of a pack with the real lua502.dll.
// in: repeated [u32 length][source][u32 length][chunk name]; out: repeated [u8 ok][u32 length][bytecode or message]
using System.Text;
using LuaCompiler;
using LuaCompiler.Compilers;
var latin = Encoding.Latin1;
using var input = new BinaryReader(new BufferedStream(File.OpenRead(args[0]), 1 << 20));
using var output = new BinaryWriter(new BufferedStream(File.Create(args[1]), 1 << 20));
var compiler = new Lua50Compiler();
var n = 0;
while (input.BaseStream.Position < input.BaseStream.Length)
{
    var source = latin.GetString(input.ReadBytes(input.ReadInt32()));
    var name = latin.GetString(input.ReadBytes(input.ReadInt32()));
    byte ok;
    byte[] result;
    try { result = compiler.CompileSource(source, latin, name); ok = 1; }
    catch (CompileException e) { result = latin.GetBytes(e.Message); ok = 0; }
    output.Write(ok);
    output.Write(result.Length);
    output.Write(result);
    n++;
}
Console.WriteLine($"{n} programs");
