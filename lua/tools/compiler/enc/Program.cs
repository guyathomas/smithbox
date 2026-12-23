using System.Text;
Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
var app = Encoding.GetEncoding("shift_jis", EncoderFallback.ExceptionFallback, DecoderFallback.ReplacementFallback);
var plain = Encoding.GetEncoding("shift_jis");
string H(string s) => string.Join(" ", s.Select(c => ((int)c).ToString("X4")));
var diff = new Dictionary<string, List<string>>();
void T(byte[] b) { var (x, y) = (H(app.GetString(b)), H(plain.GetString(b))); if (x != y) { var k = $"{y} -> {x}"; if (!diff.ContainsKey(k)) diff[k] = new(); diff[k].Add(Convert.ToHexString(b)); } }
for (var i = 0; i < 256; i++) T([(byte)i]);
foreach (var (k, v) in diff) Console.WriteLine($"single {k}: {v.Count}: {string.Join(" ", v.Take(70))}");
diff.Clear();
for (var i = 0x8000; i < 0x10000; i++) T([(byte)(i >> 8), (byte)i]);
{ var one = diff.Where(d => !d.Key.Contains("30FB")).ToList(); Console.WriteLine(one.Count + " " + string.Join(" ", one.Select(d => d.Value[0]).OrderBy(x => x))); Console.WriteLine(string.Join(" ", one.Select(d => d.Value[0][..2]).GroupBy(x => x).Select(g => g.Key + ":" + g.Count()))); var enc = Enumerable.Range(0x80, 0xFF7F).Where(c => c is < 0xD800 or > 0xDFFF).Count(c => { try { var b = app.GetBytes([(char)c]); return app.GetString(b) != ((char)c).ToString(); } catch { return false; } }); Console.WriteLine("chars that encode but do not come back: " + enc); }
diff.Clear();
var r = new Random(1); var bad = 0;
for (var n = 0; n < 200000; n++) { var b = new byte[r.Next(1, 12)]; r.NextBytes(b); if (n % 2 == 0) for (var j = 0; j < b.Length; j++) if (b[j] < 0x80) b[j] |= 0x80;
  // piecewise model: lead byte takes the next, each piece decoded alone
  var sb = new StringBuilder(); for (var j = 0; j < b.Length;) { var lead = b[j] is >= 0x81 and <= 0x9F or >= 0xE0 and <= 0xFC; var len = lead && j + 1 < b.Length ? 2 : 1; var s = plain.GetString(b, j, len); if (s == "\u30FB" && !(len == 2 && b[j] == 0x81 && b[j + 1] == 0x45)) s = "?"; sb.Append(s); j += len; }
  if (sb.ToString() != app.GetString(b)) { if (bad++ < 5) Console.WriteLine($"{Convert.ToHexString(b)}: app {H(app.GetString(b))} model {H(sb.ToString())}"); } }
Console.WriteLine($"{bad} random strings differ from the model");
using (var w = new BinaryWriter(File.Create("/home/user/lua-ref/compiler/enc.bin")))
{
    for (var n = 0; n < 300000; n++)
    {
        var b = new byte[r.Next(1, 16)]; r.NextBytes(b);
        if (n % 2 == 0) for (var j = 0; j < b.Length; j++) if (r.Next(3) > 0) b[j] |= 0x80;
        var t = Encoding.UTF8.GetBytes(app.GetString(b));
        w.Write(b.Length); w.Write(b); w.Write(t.Length); w.Write(t);
    }
}
