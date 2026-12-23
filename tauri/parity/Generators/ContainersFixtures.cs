using System.Diagnostics;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Andre.Core;
using Andre.Core.Util;
using Andre.Formats;
using Org.BouncyCastle.Crypto.Parameters;
using Org.BouncyCastle.Math;
using SoulsFormats;
using SoulsFormats.Util;
using Binder = SoulsFormats.Binder;

namespace Smithbox.Parity;

/// <summary>DCX, binders, BHD5 archives and encryption.</summary>
public sealed class ContainersFixtures : IFixtureGenerator
{
    public string Crate => "sb-containers";

    public void Generate(Fixtures fixtures)
    {
        Dcx(fixtures);
        Oodle(fixtures);
        Binders(fixtures);
        Bhd5s(fixtures);
        Archives(fixtures);
        Crypto(fixtures);
        Regulations(fixtures);
        Rsa(fixtures);
        Hashes(fixtures);
        Sorting(fixtures);
    }

    // ---- Shared ----

    /// <summary>Data both sides can make: "text" compresses well, "noise" doesn't, "mixed" starts with a chunk of noise</summary>
    private static byte[] Payload(string kind, int length)
    {
        var data = new byte[length];
        uint state = 1;
        for (int i = 0; i < length; i++)
        {
            state = unchecked(state * 1103515245 + 12345);
            var noise = kind == "noise" || kind == "mixed" && i < 0x10000;
            data[i] = noise ? (byte)(state >> 16) : (byte)(i / 7 % 61);
        }
        return data;
    }

    private static string Hash(ReadOnlySpan<byte> data) => Convert.ToHexString(MD5.HashData(data));

    private static string Hex(ReadOnlySpan<byte> data) => Convert.ToHexString(data);

    private static T Try<T>(Func<T> action, out string error)
    {
        try
        {
            error = null;
            return action();
        }
        catch (Exception e)
        {
            error = (e is TargetInvocationException { InnerException: { } inner } ? inner : e).GetType().Name;
            return default;
        }
    }

    /// <summary>
    /// What a reader makes of a file with each of its first bytes changed in turn: the start of the hash of its result,
    /// or null if it refuses the file
    /// </summary>
    private static string[] Damaged(byte[] data, int length, Func<byte[], byte[]> read)
    {
        var results = new List<string>();
        for (int i = 0; i < Math.Min(length, data.Length); i++)
        {
            foreach (var change in new byte[] { 0x01, 0x80, 0xFF })
            {
                var damaged = (byte[])data.Clone();
                damaged[i] ^= change;
                var result = Try(() => read(damaged), out _);
                results.Add(result == null ? null : Hash(result)[..8]);
            }
        }
        return results.ToArray();
    }

    private static T IgnoringAsserts<T>(bool ignore, Func<T> action)
    {
        BinaryReaderEx.IgnoreAsserts = ignore;
        try
        {
            return action();
        }
        finally
        {
            BinaryReaderEx.IgnoreAsserts = false;
        }
    }

    // ---- DCX ----

    private static void Dcx(Fixtures fixtures)
    {
        var compressed = new List<object>();
        foreach (var type in Enum.GetValues<DCX.Type>())
        {
            if (type is DCX.Type.Unknown or DCX.Type.None or DCX.Type.DCP_EDGE)
            {
                Try(() => DCX.Compress(new byte[1], type), out var error);
                compressed.Add(new { Type = type, Error = error });
                continue;
            }
            if (type is DCX.Type.DCX_KRAK or DCX.Type.DCX_KRAK_MAX)
                continue; // Below

            var payloads = new List<(string Kind, int Length)> { ("text", 0), ("text", 1000), ("noise", 300), ("text", 0x25000) };
            if (type == DCX.Type.DCX_EDGE)
                payloads.AddRange([("text", 0x10000), ("text", 0x20000), ("mixed", 0x11000)]);

            foreach (var (kind, length) in payloads)
            {
                var data = Payload(kind, length);
                var file = DCX.Compress(data, type);
                var detected = DCX.Type.Unknown;
                var back = Try(() => DCX.Decompress(file, out detected), out var error);
                // Some EDGE files it writes can't be read by anything
                string name = null;
                if (back != null)
                    fixtures.Bytes(name = $"dcx/{type}_{kind}_{length}.dcx", file);
                compressed.Add(new
                {
                    Type = type,
                    Kind = kind,
                    Length = length,
                    File = name,
                    IsDcx = DCX.Is(file),
                    Detected = detected,
                    Error = error,
                    Same = back != null && back.AsSpan().SequenceEqual(data)
                });
            }
        }
        fixtures.Json("dcx/compress.json", compressed);
        fixtures.Json("dcx/defaults.json", Enum.GetNames<DCX.DefaultType>().ToDictionary(n => n, n => (DCX.Type)Enum.Parse<DCX.DefaultType>(n)));

        var read = new List<object>();
        void Read(string name, byte[] file, bool ignoreAsserts = false, string project = null)
        {
            var path = $"dcx/{name}.dcx";
            fixtures.Bytes(path, file);
            BinaryReaderEx.CurrentProjectType = project;
            BinaryReaderEx.UseDCXHeuristicOnReadFailure = project != null;
            var type = DCX.Type.Unknown;
            var back = IgnoringAsserts(ignoreAsserts, () => Try(() => DCX.Decompress(file, out type), out _));
            BinaryReaderEx.UseDCXHeuristicOnReadFailure = false;
            read.Add(new
            {
                File = path,
                IgnoreAsserts = ignoreAsserts,
                Project = project,
                Type = back == null ? (DCX.Type?)null : type,
                back?.Length,
                Hash = back == null ? null : Hash(back)
            });
        }

        var text = Payload("text", 1000);
        Read("dcp_edge", DcpEdge([Payload("text", 0x10000), Payload("noise", 300)]));
        Read("dcp_edge_empty", DcpEdge([]));
        foreach (byte format in new byte[] { 0x01, 0x5E, 0x9C, 0x20 })
        {
            var zlib = DCX.Compress(text, DCX.Type.Zlib);
            zlib[1] = format;
            Read($"zlib_{format:x2}", zlib);
        }
        Read("too_short", [0x78, 0xDA, 0]);
        Read("not_dcx", Encoding.ASCII.GetBytes("BND4 and more"));

        // A compressed size that ends within the stream
        var dflt = DCX.Compress(Payload("noise", 5000), DCX.Type.DCX_DFLT_10000_44_9);
        dflt[0x23] = 0xFF;
        dflt[0x22] = 0x05;
        Read("dflt_cut_short", dflt);
        var zstd = DCX.Compress(Payload("noise", 5000), DCX.Type.DCX_ZSTD);
        zstd[0x23] = 0xFF;
        zstd[0x22] = 0x05;
        Read("zstd_cut_short", zstd);

        // An uncompressed size that is wrong
        foreach (var type in new[] { DCX.Type.DCX_DFLT_10000_44_9, DCX.Type.DCX_ZSTD, DCX.Type.DCX_EDGE })
        {
            var file = DCX.Compress(text, type);
            BigEndian(file, 0x1C, 744);
            if (type == DCX.Type.DCX_EDGE)
                BigEndian(file, 0x60, 744); // The size of the last chunk, checked against the other
            Read($"{type}_too_small", file);
            BigEndian(file, 0x1C, 5000);
            if (type == DCX.Type.DCX_EDGE)
                BigEndian(file, 0x60, 5000);
            Read($"{type}_too_large", file);
        }

        // Header values no known game has
        var odd = DCX.Compress(text, DCX.Type.DCX_DFLT_11000_44_9);
        odd[0x30] = 7;
        Read("dflt_odd_level", odd);
        Read("dflt_odd_level_ignored", odd, ignoreAsserts: true);
        Read("dflt_odd_level_heuristic", odd, project: "SDT");
        foreach (var project in new[] { "DES", "DS1", "DS1R", "DS2", "DS2S", "BB", "DS3", "SDT", "ER", "AC6", "NR" })
            Read($"dflt_odd_level_{project}", odd, ignoreAsserts: true, project: project);
        odd = DCX.Compress(text, DCX.Type.DCX_DFLT_10000_24_9);
        odd[0x05] = 7;
        Read("dflt_odd_unk04", odd);
        Read("dflt_odd_unk04_ignored", odd, ignoreAsserts: true);

        fixtures.Json("dcx/read.json", read);

        var damaged = new List<object>();
        foreach (var type in new[]
                 {
                     DCX.Type.Zlib, DCX.Type.DCP_EDGE, DCX.Type.DCP_DFLT, DCX.Type.DCX_ZSTD, DCX.Type.DCX_EDGE,
                     DCX.Type.DCX_DFLT_10000_24_9, DCX.Type.DCX_DFLT_11000_44_9_15
                 })
        {
            // The compressed data as well as the header
            var name = type == DCX.Type.DCP_EDGE ? "dcx/dcp_edge_small.dcx" : $"dcx/{type}_text_1000.dcx";
            var file = type == DCX.Type.DCP_EDGE ? DcpEdge([text, Payload("noise", 30)]) : DCX.Compress(text, type);
            if (type == DCX.Type.DCP_EDGE)
                fixtures.Bytes(name, file);
            foreach (var ignore in new[] { false, true })
            {
                damaged.Add(new
                {
                    File = name,
                    IgnoreAsserts = ignore,
                    Results = IgnoringAsserts(ignore, () => Damaged(file, file.Length, d => DCX.Decompress(d, out _)))
                });
            }
        }
        fixtures.Json("dcx/damaged.json", damaged);
    }

    private static void BigEndian(byte[] data, int offset, int value) =>
        System.Buffers.Binary.BinaryPrimitives.WriteInt32BigEndian(data.AsSpan(offset), value);

    /// <summary>SoulsFormats can only read this one, so it is written by hand. The second and later chunks are stored</summary>
    private static byte[] DcpEdge(byte[][] chunks)
    {
        var data = new BinaryWriterEx(true);
        var table = new List<(int Offset, int Size, int Compressed)>();
        foreach (var chunk in chunks)
        {
            var stored = chunk;
            if (table.Count == 0)
            {
                using var stream = new MemoryStream();
                using (var deflate = new System.IO.Compression.DeflateStream(stream, System.IO.Compression.CompressionMode.Compress))
                    deflate.Write(chunk);
                stored = stream.ToArray();
            }
            table.Add(((int)data.Position, stored.Length, table.Count == 0 ? 1 : 0));
            data.WriteBytes(stored);
            data.Pad(0x10);
        }
        var bytes = data.FinishBytes();

        var bw = new BinaryWriterEx(true);
        bw.WriteASCII("DCP\0EDGE");
        foreach (var value in new[] { 0x20, 0x9000000, 0x10000, 0, 0, 0x00100100 })
            bw.WriteInt32(value);
        bw.WriteASCII("DCS\0");
        bw.WriteInt32(chunks.Sum(c => c.Length));
        bw.WriteInt32(bytes.Length);
        bw.WriteInt32(0);
        bw.WriteBytes(bytes);
        bw.WriteASCII("DCA\0");
        bw.WriteInt32(0x28 + chunks.Length * 0x10);
        bw.WriteASCII("EgdT");
        foreach (var value in new[] { 0x00010000, 0x20, 0x10, 0x10000, 0x20 + chunks.Length * 0x10, chunks.Length, 0x100000 })
            bw.WriteInt32(value);
        foreach (var (offset, size, compressed) in table)
            foreach (var value in new[] { 0, offset, size, compressed })
                bw.WriteInt32(value);
        return bw.FinishBytes();
    }

    /// <summary>Oodle itself can't be distributed; a library with the same functions stands in for it</summary>
    private static void Oodle(Fixtures fixtures)
    {
        var source = Path.Join(fixtures.Directory, "..", "fake_oodle", "lib.rs");
        foreach (var version in new[] { 6, 8, 9 })
        {
            var output = Path.Join(AppContext.BaseDirectory, SoulsFormats.Oodle.LibraryFileName(version));
            var start = new ProcessStartInfo("rustc", ["--edition=2021", "--crate-type=cdylib", "--crate-name=fake_oodle", "-Adead_code", $"-o{output}", source]);
            if (version == 6)
                start.ArgumentList.Add("--cfg=oodle6");
            using var process = Process.Start(start);
            process.WaitForExit();
            if (process.ExitCode != 0)
                throw new InvalidOperationException("rustc could not compile the stand-in for Oodle.");
        }

        var data = Payload("text", 1001);
        foreach (var type in new[] { DCX.Type.DCX_KRAK, DCX.Type.DCX_KRAK_MAX })
        {
            var file = DCX.Compress(data, type);
            if (!DCX.Decompress(file, out var detected).AsSpan().SequenceEqual(data) || detected != type)
                throw new InvalidOperationException("The stand-in for Oodle doesn't round-trip.");
            fixtures.Bytes($"dcx/{type}_text_1001.dcx", file);
        }

        // The newer versions are only used without version 6
        foreach (var version in new[] { 8, 9 })
        {
            var type = typeof(DCX).Assembly.GetType($"SoulsFormats.Oodle2{version}");
            var oodle = (IOodleCompressor)Activator.CreateInstance(type, true);
            var compressed = oodle.Compress(data, SoulsFormats.Oodle.OodleLZ_Compressor.OodleLZ_Compressor_Kraken,
                SoulsFormats.Oodle.OodleLZ_CompressionLevel.OodleLZ_CompressionLevel_Optimal2);
            if (!oodle.Decompress(compressed, data.Length).Span.SequenceEqual(data))
                throw new InvalidOperationException("The stand-in for Oodle doesn't round-trip.");
            fixtures.Bytes($"dcx/oodle{version}.bin", compressed);
        }
    }

    // ---- Binders ----

    private static readonly byte[] BinderFormats = [0x2E, 0x3E, 0x00, 0x02, 0x04, 0x08, 0x0C, 0x24, 0x54, 0x74, 0x2F, 0x6E, 0xAE, 0xAF, 0xFF];

    private sealed record Parts(byte[] Bhd, byte[] Bdt);

    private static void Binders(Fixtures fixtures)
    {
        foreach (var kind in new[] { "BND3", "BND4", "BXF3", "BXF4" })
        {
            var blob = new MemoryStream();
            var cases = new List<object>();

            object Store(Parts parts)
            {
                if (parts == null)
                    return null;
                var offset = blob.Position;
                blob.Write(parts.Bhd);
                if (parts.Bdt != null)
                    blob.Write(parts.Bdt);
                return new { Offset = offset, Bhd = parts.Bhd.Length, Bdt = parts.Bdt?.Length ?? 0 };
            }

            void Add(IBinder binder)
            {
                var parts = Try(() => Write(binder), out var writeError);
                string readError = null;
                var read = parts == null ? null : Try(() => Read(kind, parts), out readError);
                var rewritten = read == null ? null : Write(read);
                var same = rewritten != null && rewritten.Bhd.AsSpan().SequenceEqual(parts.Bhd)
                    && (parts.Bdt == null || rewritten.Bdt.AsSpan().SequenceEqual(parts.Bdt));
                cases.Add(new
                {
                    Source = Describe(binder),
                    WriteError = writeError,
                    Written = Store(parts),
                    ReadError = readError,
                    Read = read == null ? null : Describe(read),
                    Headers = read == null ? null : Headers(kind, parts),
                    RewrittenSame = same,
                    Rewritten = same ? null : Store(rewritten)
                });
            }

            int index = 0;
            foreach (var format in BinderFormats)
            {
                foreach (var (bigEndian, bitBigEndian) in new[] { (false, false), (true, true), (true, false), (false, true) })
                {
                    Add(MakeBinder(kind, (Binder.Format)format, bigEndian, bitBigEndian, index++, BinderFiles((Binder.Format)format)));
                }
            }
            Add(MakeBinder(kind, Binder.Format.IDs | Binder.Format.Names1, false, false, 0, []));
            Add(MakeBinder(kind, Binder.Format.IDs | Binder.Format.Names1, true, true, 1, []));
            // A file without the name the format needs
            Add(MakeBinder(kind, Binder.Format.IDs | Binder.Format.Names1, false, false, 0, [new BinderFile { Name = null }]));
            Add(MakeBinder(kind, Binder.Format.IDs, false, false, 0, [new BinderFile { Name = null }]));
            // A version of the maximum length, and one that is too long
            foreach (var version in new[] { "24M31X59", "123456789", "" })
            {
                var binder = MakeBinder(kind, Binder.Format.IDs | Binder.Format.Names1, false, false, 2, BinderFiles(Binder.Format.Names1));
                binder.Version = version;
                Add(binder);
            }
            if (kind == "BXF4")
            {
                // BND4 can have these two as well
                foreach (byte extended in new byte[] { 1, 0x80 })
                {
                    var binder = (BXF4)MakeBinder(kind, Binder.Format.IDs, false, false, 0, BinderFiles(Binder.Format.IDs));
                    binder.Extended = extended;
                    Add(binder);
                }
                // The size of the BDT's header, which isn't always right in the games' files
                var split = Write(MakeBinder(kind, Binder.Format.IDs, false, false, 0, BinderFiles(Binder.Format.IDs)));
                fixtures.Json("binder/BXF4_header_sizes.json", new byte[] { 0x20, 0x30, 0x40, 0x50 }.Select(size =>
                {
                    var bdt = (byte[])split.Bdt.Clone();
                    bdt[0x10] = size;
                    return new { Bhd = Hex(split.Bhd), Bdt = Hex(bdt), IsRead = Try(() => Read(kind, split with { Bdt = bdt }), out _) != null };
                }));
            }

            fixtures.Bytes($"binder/{kind}.bin", blob.ToArray());
            fixtures.Json($"binder/{kind}.json", cases);

            // Compressed files: the bytes depend on the compression library, so only the values are compared
            var compressed = MakeBinder(kind, Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Compression, false, false, 0,
            [
                new BinderFile((Binder.FileFlags)0x03, 1, "zlib.bin", Payload("text", 1000)),
                new BinderFile((Binder.FileFlags)0x01, 2, "dflt.bin", Payload("text", 2000)) { CompressionType = DCX.Type.DCX_DFLT_10000_44_9 },
                new BinderFile((Binder.FileFlags)0x03, 3, "empty.bin", Array.Empty<byte>()),
                new BinderFile((Binder.FileFlags)0x02, 4, "plain.bin", Payload("text", 20))
            ]);
            var compressedParts = Write(compressed);
            fixtures.Bytes($"binder/{kind}_compressed.bhd", compressedParts.Bhd);
            if (compressedParts.Bdt != null)
                fixtures.Bytes($"binder/{kind}_compressed.bdt", compressedParts.Bdt);
            fixtures.Json($"binder/{kind}_compressed.json", new
            {
                Read = Describe(Read(kind, compressedParts)),
                Headers = Headers(kind, compressedParts)
            });

            // The setting for a DCX with an unknown header is for those inside a binder too
            var inner = DCX.Compress(Payload("text", 100), DCX.Type.DCX_DFLT_11000_44_9);
            inner[0x30] = 7;
            // Written as if it weren't compressed, with the flag set afterwards
            var odd = Write(MakeBinder(kind, Binder.Format.IDs | Binder.Format.Names1, false, false, 0, [new BinderFile((Binder.FileFlags)0x02, 1, "odd.bin", inner)]));
            odd.Bhd[kind is "BND3" or "BXF3" ? 0x20 : 0x40] = 0xC0;
            var oddResults = new List<object>();
            foreach (var project in new[] { null, "SDT" })
            {
                BinaryReaderEx.CurrentProjectType = project;
                BinaryReaderEx.UseDCXHeuristicOnReadFailure = project != null;
                var read = IgnoringAsserts(true, () => Try(() => Read(kind, odd), out _));
                BinaryReaderEx.UseDCXHeuristicOnReadFailure = false;
                oddResults.Add(new { Project = project, Read = read == null ? null : Describe(read) });
            }
            fixtures.Json($"binder/{kind}_odd_dcx.json", new { Bhd = Hex(odd.Bhd), Bdt = odd.Bdt == null ? null : Hex(odd.Bdt), Results = oddResults });

            // Damaged files
            var damaged = new List<object>();
            foreach (var bigEndian in new[] { false, true })
            {
                foreach (var ignore in new[] { false, true })
                {
                    var format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Compression;
                    var files = new List<BinderFile> { new((Binder.FileFlags)0x02, 7, "a.b", new byte[] { 1, 2, 3 }), new((Binder.FileFlags)0x40, 8, "c", new byte[] { 4 }) };
                    var parts = Write(MakeBinder(kind, format, bigEndian, bigEndian, 0, files));
                    byte[] Rewrite(Parts p)
                    {
                        var written = Write(Read(kind, p));
                        return [.. written.Bhd, .. written.Bdt ?? []];
                    }
                    damaged.Add(new
                    {
                        BigEndian = bigEndian,
                        IgnoreAsserts = ignore,
                        Bhd = Hex(parts.Bhd),
                        Bdt = parts.Bdt == null ? null : Hex(parts.Bdt),
                        BhdResults = IgnoringAsserts(ignore, () => Damaged(parts.Bhd, 1000, d => Rewrite(parts with { Bhd = d }))),
                        BdtResults = parts.Bdt == null ? null : IgnoringAsserts(ignore, () => Damaged(parts.Bdt, 1000, d => Rewrite(parts with { Bdt = d })))
                    });
                }
            }
            fixtures.Json($"binder/{kind}_damaged.json", damaged);
        }

        // Hash tables with many files, and with enough equal hashes that the order depends on the sorting algorithm
        foreach (var (count, names) in new[] { (6, 6), (13, 13), (14, 1), (40, 1), (400, 5), (700, 700), (1000, 90) })
        {
            var bnd = new BND4 { Version = "hash", Format = Binder.Format.Names1 | Binder.Format.IDs, Unicode = false };
            for (int i = 0; i < count; i++)
            {
                var name = $"{(i % 2 == 0 ? "N:\\" : "/")}M{i * 7919 % names:X}Ａ.{(i % 3 == 0 ? "TPF" : "tpf")}";
                bnd.Files.Add(new BinderFile { ID = i, Name = names == 1 ? "same" : name });
            }
            fixtures.Bytes($"binder/hash_table_{count}_{names}.bnd", bnd.Write());
        }

        // Whole binders inside a DCX
        var wrapped = MakeBinder("BND4", Binder.Format.IDs | Binder.Format.Names1, false, false, 0, BinderFiles(Binder.Format.Names1 | Binder.Format.IDs));
        fixtures.Bytes("binder/BND4.bnd.dcx", ((BND4)wrapped).Write(DCX.Type.DCX_DFLT_10000_44_9));
        fixtures.Bytes("binder/BND4.bnd", ((BND4)wrapped).Write(DCX.Type.None));

        fixtures.Json("binder/timestamps.json", new[]
        {
            new DateTime(2007, 4, 7, 17, 6, 0), new DateTime(2000, 1, 1, 0, 0, 59), new DateTime(2099, 12, 31, 23, 59, 0)
        }.Select(d => new { d.Year, d.Month, d.Day, d.Hour, d.Minute, Version = SFUtil.DateToBinderTimestamp(d).TrimEnd('\0') }));
    }

    private static List<BinderFile> BinderFiles(Binder.Format format)
    {
        var names = Binder.HasNames(format);
        return
        [
            new BinderFile((Binder.FileFlags)0x02, 0, names ? @"N:\FRPG\data\Msg\a.tpf" : null, new byte[] { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 }),
            new BinderFile((Binder.FileFlags)0xC0, -5, names ? "地図\\b" : null, Array.Empty<byte>()),
            new BinderFile((Binder.FileFlags)0x24, 0x01020304, names ? "" : null, Payload("noise", 33)),
            new BinderFile((Binder.FileFlags)0x00, 9, names ? "c.hkx" : null, Array.Empty<byte>())
        ];
    }

    private static IBinder MakeBinder(string kind, Binder.Format format, bool bigEndian, bool bitBigEndian, int index, List<BinderFile> files)
    {
        var version = "17E16N2";
        // The hash table needs names
        var extended = Binder.HasNames(format) || files.Count == 0 ? new byte[] { 4, 0, 4, 1, 0x80 }[index % 5] : (byte)0;
        if (kind == "BXF4" && extended != 4)
            extended = 0;
        return kind switch
        {
            "BND3" => new BND3
            {
                Files = files, Version = version, Format = format, BigEndian = bigEndian, BitBigEndian = bitBigEndian,
                Unk18 = index % 3 == 1 ? int.MinValue : 0
            },
            "BND4" => new BND4
            {
                Files = files, Version = version, Format = format, BigEndian = bigEndian, BitBigEndian = bitBigEndian,
                Unk04 = index % 3 == 1, Unk05 = index % 4 == 2, Unicode = index % 2 == 0, Extended = extended
            },
            "BXF3" => new BXF3 { Files = files, Version = version, Format = format, BigEndian = bigEndian, BitBigEndian = bitBigEndian },
            _ => new BXF4
            {
                Files = files, Version = version, Format = format, BigEndian = bigEndian, BitBigEndian = bitBigEndian,
                Unk04 = index % 3 == 1, Unk05 = index % 4 == 2, Unicode = index % 2 == 0, Extended = extended, PadHeaderEnd = index % 5 != 2
            }
        };
    }

    private static Parts Write(IBinder binder)
    {
        byte[] bhd, bdt = null;
        switch (binder)
        {
            case BND3 bnd3: bhd = bnd3.Write(); break;
            case BND4 bnd4: bhd = bnd4.Write(); break;
            case BXF3 bxf3: bxf3.Write(out bhd, out bdt); break;
            case BXF4 bxf4: bxf4.Write(out bhd, out bdt); break;
            default: throw new ArgumentException("Unknown binder.");
        }
        return new Parts(bhd, bdt);
    }

    private static IBinder Read(string kind, Parts parts) => kind switch
    {
        "BND3" => BND3.Read(parts.Bhd),
        "BND4" => BND4.Read(parts.Bhd),
        "BXF3" => BXF3.Read((Memory<byte>)parts.Bhd, (Memory<byte>)parts.Bdt),
        _ => BXF4.Read((Memory<byte>)parts.Bhd, (Memory<byte>)parts.Bdt)
    };

    /// <summary>What the readers that load files one by one give</summary>
    private static object Headers(string kind, Parts parts)
    {
        using BinderReader reader = kind switch
        {
            "BND3" => new BND3Reader(parts.Bhd),
            "BND4" => new BND4Reader(parts.Bhd),
            "BXF3" => new BXF3Reader((Memory<byte>)parts.Bhd, (Memory<byte>)parts.Bdt),
            _ => new BXF4Reader((Memory<byte>)parts.Bhd, (Memory<byte>)parts.Bdt)
        };
        return reader.Files.Select(f => new[] { f.CompressedSize, f.UncompressedSize, f.DataOffset }).ToArray();
    }

    private static object Describe(IBinder binder)
    {
        dynamic b = binder;
        return new
        {
            binder.Version,
            Format = (int)binder.Format,
            BigEndian = (bool)b.BigEndian,
            BitBigEndian = (bool)b.BitBigEndian,
            Unk18 = binder is BND3 bnd3 ? bnd3.Unk18 : 0,
            Unk04 = binder is BND4 or BXF4 && (bool)b.Unk04,
            Unk05 = binder is BND4 or BXF4 && (bool)b.Unk05,
            Unicode = binder is BND4 or BXF4 && (bool)b.Unicode,
            Extended = binder is BND4 or BXF4 ? (int)(byte)b.Extended : 0,
            PadHeaderEnd = binder is BXF4 bxf4 && bxf4.PadHeaderEnd,
            Files = binder.Files.Select(f => new
            {
                Flags = (int)f.Flags, f.ID, f.Name, Bytes = Hex(f.Bytes.Span), Compression = f.CompressionType
            }).ToArray()
        };
    }

    // ---- BHD5 ----

    private static byte[] Write(BHD5 bhd)
    {
        using var stream = new MemoryStream();
        bhd.Write(stream);
        return stream.ToArray();
    }

    private static BHD5 SampleBhd(BHD5.Game game, bool bigEndian, bool hashes) => new(game)
    {
        BigEndian = bigEndian,
        Unk05 = hashes,
        Salt = hashes ? "FDP_dvdbnd" : "",
        Buckets =
        [
            [
                new BHD5.FileHeader { FileNameHash = 0x8123456789ABCDEF, PaddedFileSize = 0x40, UnpaddedFileSize = 0x3B, FileOffset = 0x10 },
                new BHD5.FileHeader
                {
                    FileNameHash = 77, PaddedFileSize = 0x30, UnpaddedFileSize = 0x7FFFFFFFFF, FileOffset = 0x123456789A,
                    SHAHash = hashes ? new BHD5.SHAHash { Hash = Payload("noise", 32), Ranges = [new(0, 0x10), new(-1, -1)] } : null
                }
            ],
            [],
            [
                new BHD5.FileHeader
                {
                    FileNameHash = uint.MaxValue, PaddedFileSize = -1, UnpaddedFileSize = -1, FileOffset = -1,
                    AESKey = hashes ? new BHD5.AesKey { Key = Payload("text", 16), Ranges = [new(0, 0x20)] } : null
                },
                new BHD5.FileHeader
                {
                    FileNameHash = 5, PaddedFileSize = 0x10, UnpaddedFileSize = 0, FileOffset = 0,
                    SHAHash = hashes ? new BHD5.SHAHash() : null,
                    AESKey = hashes ? new BHD5.AesKey { Key = Payload("noise", 16), Ranges = [new(0, 0x10), new(-1, -1), new(0x20, 0x20)] } : null
                }
            ]
        ]
    };

    /// <summary>
    /// SoulsFormats writes the offsets of the hash and key of Elden Ring files the other way round than it reads them.
    /// Puts them in the order it reads.
    /// </summary>
    private static byte[] SwapEldenRingOffsets(BHD5 bhd, byte[] data)
    {
        data = (byte[])data.Clone();
        var reader = new BinaryReaderEx(bhd.BigEndian, data);
        var offset = reader.GetInt32(0x14) + bhd.Buckets.Count * 8;
        foreach (var _ in bhd.Buckets.SelectMany(b => b))
        {
            var first = data.AsSpan(offset + 0x18, 8).ToArray();
            data.AsSpan(offset + 0x20, 8).CopyTo(data.AsSpan(offset + 0x18));
            first.CopyTo(data.AsSpan(offset + 0x20));
            offset += 0x28;
        }
        return data;
    }

    private static object Describe(BHD5 bhd) => bhd == null ? null : new
    {
        bhd.BigEndian,
        bhd.Unk05,
        bhd.Salt,
        Buckets = bhd.Buckets.Select(b => b.Select(f => new
        {
            f.FileNameHash,
            f.PaddedFileSize,
            f.UnpaddedFileSize,
            f.FileOffset,
            Sha = f.SHAHash == null ? null : new { Hash = Hex(f.SHAHash.Hash), Ranges = Ranges(f.SHAHash.Ranges) },
            Aes = f.AESKey == null ? null : new { Key = Hex(f.AESKey.Key), Ranges = Ranges(f.AESKey.Ranges) }
        }))
    };

    private static long[] Ranges(List<BHD5.Range> ranges) => ranges.SelectMany(r => new[] { r.StartOffset, r.EndOffset }).ToArray();

    private static void Bhd5s(Fixtures fixtures)
    {
        var cases = new List<object>();
        foreach (var game in Enum.GetValues<BHD5.Game>())
        {
            foreach (var bigEndian in new[] { false, true })
            {
                foreach (var hashes in new[] { false, true })
                {
                    var bhd = SampleBhd(game, bigEndian, hashes);
                    var written = Write(bhd);
                    var file = game == BHD5.Game.EldenRing ? SwapEldenRingOffsets(bhd, written) : written;
                    var read = BHD5.Read(file, game);
                    cases.Add(new
                    {
                        Game = game,
                        Source = Describe(bhd),
                        Written = Hex(written),
                        File = Hex(file),
                        Read = Describe(read),
                        Rewritten = Hex(Write(read)),
                        Damaged = Damaged(file, 0x60, d => Write(BHD5.Read(d, game)))
                    });
                }
            }
            var empty = Write(new BHD5(game));
            cases.Add(new
            {
                Game = game,
                Source = Describe(new BHD5(game)),
                Written = Hex(empty),
                File = Hex(empty),
                Read = Describe(BHD5.Read(empty, game)),
                Rewritten = Hex(Write(BHD5.Read(empty, game))),
                Damaged = Damaged(empty, 0x60, d => Write(BHD5.Read(d, game)))
            });
        }
        fixtures.Json("bhd5.json", cases);

        // Decrypting parts of a file, also with ranges that aren't valid
        var decrypt = new List<object>();
        long[][] ranges = [[], [0, 0x30], [0x10, 0x20, 0x20, 0x30], [-1, -1, 0, 0x10], [0x10, 0x10], [-1, 0x10], [0, 0x18], [0, 0x40], [0x20, 0x10], [-0x10, 0]];
        foreach (var range in ranges)
        {
            var key = new BHD5.AesKey { Key = Payload("noise", 16), Ranges = range.Chunk(2).Select(r => new BHD5.Range(r[0], r[1])).ToList() };
            var data = Payload("text", 0x30);
            Try(() => { key.Decrypt(data); return 0; }, out var error);
            decrypt.Add(new { Ranges = range, Error = error, Data = error == null ? Hex(data) : null });
        }
        fixtures.Json("bhd5_decrypt.json", decrypt);
    }

    private static void Archives(Fixtures fixtures)
    {
        // A key pair of our own for Dark Souls II, whose keys are in files beside the archives. Always the same one,
        // which BouncyCastle's generator doesn't give even when its random numbers are the same
        var seed = Payload("noise", 128);
        var primes = seed.Chunk(64).Select(bytes =>
        {
            var prime = new BigInteger(1, bytes).SetBit(511).SetBit(510).SetBit(0);
            while (!prime.IsProbablePrime(100))
                prime = prime.Add(BigInteger.Two);
            return prime;
        }).ToArray();
        var modulus = primes[0].Multiply(primes[1]);
        var exponent = BigInteger.ValueOf(65537);
        var phi = primes[0].Subtract(BigInteger.One).Multiply(primes[1].Subtract(BigInteger.One));
        var privateExponent = exponent.ModInverse(phi);
        var der = new Org.BouncyCastle.Asn1.X509.RsaPublicKeyStructure(modulus, exponent).GetDerEncoded();
        var pem = $"-----BEGIN RSA PUBLIC KEY-----\r\n{Convert.ToBase64String(der, Base64FormattingOptions.InsertLineBreaks)}\r\n-----END RSA PUBLIC KEY-----\r\n";

        var archives = new List<object>();
        foreach (var (game, name) in new[] { (Game.DS1, "dvdbnd0.bhd5"), (Game.DS2, "LqChrEbl.bhd"), (Game.DS2S, "GameDataEbl.bhd"), (Game.DS3, "Data1.bhd"), (Game.ER, "sd/sd.bhd") })
        {
            var bhdGame = game.AsBhdGame().Value;
            var bdt = new BinaryWriterEx(false);
            bdt.WriteASCII("BDF3 not a real header", true);
            var bhd = new BHD5(bhdGame) { BigEndian = false, Salt = "salt", Buckets = [[], [], []] };
            foreach (var path in new[] { "/map/a.msb", "/chr/c0000.anibnd.dcx", "/empty.bin", "/map/A.MSB" })
            {
                var contents = Payload("noise", path switch { "/empty.bin" => 0, "/map/A.MSB" => 50, _ => 100 + path.Length });
                bdt.Pad(0x10);
                var hash = BhdDictionary.ComputeHash(path, bhdGame);
                var file = new BHD5.FileHeader { FileNameHash = hash, FileOffset = bdt.Position, UnpaddedFileSize = contents.Length };
                if (path.EndsWith("dcx") && bhdGame >= BHD5.Game.DarkSouls2)
                {
                    Array.Resize(ref contents, (contents.Length + 15) / 16 * 16);
                    file.AESKey = new BHD5.AesKey { Key = Payload("noise", 16), Ranges = [new(0, 0x20), new(-1, -1), new(0x40, 0x50)] };
                    using var aes = Aes.Create();
                    aes.Key = file.AESKey.Key;
                    foreach (var (start, length) in new[] { (0, 0x20), (0x40, 0x10) })
                        aes.EncryptEcb(contents.AsSpan(start, length), contents.AsSpan(start, length), PaddingMode.None);
                }
                file.PaddedFileSize = contents.Length;
                bdt.WriteBytes(contents);
                bhd.Buckets[(int)(hash % 3)].Add(file);
            }

            var header = Write(bhd);
            if (bhdGame == BHD5.Game.EldenRing)
                header = SwapEldenRingOffsets(bhd, header);
            var folder = $"archive/{game}";
            if (game is Game.DS2 or Game.DS2S)
            {
                // Encrypted with the private key, 127 bytes at a time
                using var encrypted = new MemoryStream();
                foreach (var chunk in header.Chunk(127))
                {
                    var block = new BigInteger(1, [.. chunk, .. new byte[127 - chunk.Length]]).ModPow(privateExponent, modulus).ToByteArrayUnsigned();
                    encrypted.Write(new byte[128 - block.Length]);
                    encrypted.Write(block);
                }
                header = encrypted.ToArray();
                // One of them with a byte order mark, which File.ReadAllText leaves out
                byte[] mark = game == Game.DS2 ? [0xEF, 0xBB, 0xBF] : [];
                fixtures.Bytes($"{folder}/{name.Replace("Ebl.bhd", "KeyCode.pem")}", [.. mark, .. Encoding.ASCII.GetBytes(pem)]);
            }
            var bdtName = Path.ChangeExtension(name, ".bdt");
            fixtures.Bytes($"{folder}/{name}", header);
            fixtures.Bytes($"{folder}/{bdtName}", bdt.FinishBytes());

            var root = Path.Join(fixtures.Directory, folder);
            using var archive = new BinderArchive(Path.Join(root, name), Path.Join(root, bdtName), game);
            var missing = BhdDictionary.ComputeHash("/missing", bhdGame);
            archives.Add(new
            {
                Game = game,
                Bhd = name,
                Bdt = bdtName,
                WasEncrypted = archive.BhdWasEncrypted,
                Found = BinderArchive.FindBHDs(root, game).Select(p => Path.GetRelativePath(root, p)).ToArray(),
                Files = archive.EnumerateFiles().Select(f => new
                {
                    f.FileNameHash,
                    Data = Hex(archive.ReadFile(f)),
                    FromHash = Hex(archive.TryReadFileFromHash(f.FileNameHash))
                }).ToArray(),
                Missing = missing,
                HasMissing = archive.TryGetFileFromHash(missing) != null
            });
        }
        fixtures.Json("archive/archives.json", archives);

        fixtures.Json("archive/games.json", Enum.GetValues<Game>().Select(game => new
        {
            Game = game,
            BhdGame = game.AsBhdGame(),
            Archives = Try(() => BinderArchive.GetArchiveNames(game).Select(n => n.Replace('\\', '/')).ToArray(), out _)
        }));
    }

    // ---- Encryption ----

    private static void Crypto(Fixtures fixtures)
    {
        var iv = Payload("noise", 16);
        // Overflows into every byte of the counter
        var highIv = Enumerable.Repeat((byte)0xFF, 16).ToArray();
        var aesCases = new List<object>();
        foreach (var keyLength in new[] { 16, 24, 32 })
        {
            var key = Payload("text", keyLength);
            foreach (var length in new[] { 0, 5, 16, 200 })
            {
                var data = Payload("noise", length);
                using var aes = Aes.Create();
                aes.Key = key;
                aesCases.Add(new
                {
                    KeyLength = keyLength,
                    Length = length,
                    DecryptEcb = Hex(CryptographyUtility.DecryptAesEcb(new MemoryStream(data), key)),
                    DecryptCbc = Hex(CryptographyUtility.DecryptAesCbc(new MemoryStream(data), key, iv)),
                    DecryptCtr = Hex(CryptographyUtility.DecryptAesCtr(new MemoryStream(data), key, highIv)),
                    EncryptCtr = Hex(CryptographyUtility.EncryptAesCtr(data, key, highIv))
                });
            }
        }

        var encryptByteArray = typeof(SFUtil).GetMethod("EncryptByteArray", BindingFlags.NonPublic | BindingFlags.Static);
        var byteArrays = new List<object>();
        foreach (var length in new[] { 0, 15, 16, 100 })
        {
            var key = Payload("text", 32);
            var encrypted = (byte[])encryptByteArray.Invoke(null, [key, Payload("noise", length), iv]);
            // Cut off within a block, which is read as if zeroes followed
            var cut = encrypted[..^3];
            byteArrays.Add(new
            {
                Length = length,
                Encrypted = Hex(encrypted),
                Decrypted = Hex(SFUtil.DecryptByteArray(key, encrypted)),
                CutDecrypted = Hex(SFUtil.DecryptByteArray(key, cut))
            });
        }

        var saves = new List<object>();
        foreach (var length in new[] { 0, 16, 160 })
        {
            var data = Payload("text", length);
            byte[] Encrypt(byte[] fixedIv)
            {
                using var aes = Aes.Create();
                aes.Key = Keys.DS3_SAVE_KEY;
                byte[] body = [.. fixedIv, .. aes.EncryptCbc(data, fixedIv, PaddingMode.None)];
                return [.. MD5.HashData(body), .. body];
            }
            // SoulsFormats only encrypts with a random IV, so the fixture is made here and checked to be the same
            var random = SFUtil.EncryptSL2File(data, Keys.DS3_SAVE_KEY);
            if (!random.AsSpan().SequenceEqual(Encrypt(random[16..32])))
                throw new InvalidOperationException("Save files aren't encrypted as SoulsFormats does.");
            var encrypted = Encrypt(iv);
            saves.Add(new { Length = length, Encrypted = Hex(encrypted), Decrypted = Hex(SFUtil.DecryptSL2File(encrypted, Keys.DS3_SAVE_KEY)) });
        }

        fixtures.Json("crypto.json", new
        {
            Keys = typeof(Keys).GetFields(BindingFlags.Public | BindingFlags.Static).ToDictionary(f => f.Name, f => Hex((byte[])f.GetValue(null))),
            Aes = aesCases,
            ByteArrays = byteArrays,
            Saves = saves
        });
    }

    private static void Regulations(Fixtures fixtures)
    {
        BND4 Regulation() => (BND4)MakeBinder("BND4", Binder.Format.IDs | Binder.Format.Names1, false, false, 0, BinderFiles(Binder.Format.Names1));
        var iv = Payload("noise", 16);

        var encrypt = new Dictionary<Game, Func<BND4, DCX.Type, byte[]>>
        {
            [Game.DS3] = (b, c) => SFUtil.EncryptDS3Regulation(b, iv, c),
            [Game.ER] = (b, c) => SFUtil.EncryptERRegulation(b, iv, c),
            [Game.AC6] = (b, c) => SFUtil.EncryptAC6Regulation(b, iv, c),
            [Game.NR] = (b, c) => SFUtil.EncryptNightreignRegulation(b, iv, c),
            // Only read by SoulsFormats: an 11 byte IV, 21 bytes of something else, then the encrypted data
            [Game.DS2] = (b, c) =>
            {
                byte[] counter = [0x80, .. iv[..11], 0, 0, 0, 1];
                return [.. iv, .. new byte[16], .. CryptographyUtility.EncryptAesCtr(b.Write(c), Keys.DS2_REGULATION_KEY, counter)];
            }
        };
        encrypt[Game.DS2S] = encrypt[Game.DS2];
        var decrypt = new Dictionary<Game, Func<byte[], BND4>>
        {
            [Game.DS3] = SFUtil.DecryptDS3Regulation,
            [Game.ER] = SFUtil.DecryptERRegulation,
            [Game.AC6] = SFUtil.DecryptAC6Regulation,
            [Game.NR] = SFUtil.DecryptNightreignRegulation,
            [Game.DS2] = b => SFUtil.DecryptDS2Regulation((Memory<byte>)b),
            [Game.DS2S] = b => SFUtil.DecryptDS2Regulation((Memory<byte>)b)
        };

        var cases = new List<object>();
        foreach (var (game, encryptGame) in encrypt)
        {
            foreach (var compression in new[] { DCX.Type.None, DCX.Type.DCX_ZSTD, DCX.Type.DCX_DFLT_10000_44_9 })
            {
                var plain = Regulation().Write(compression);
                var encrypted = encryptGame(Regulation(), compression);
                cases.Add(new
                {
                    Game = game,
                    Compression = compression,
                    Encrypted = Hex(encrypted),
                    Decrypted = decrypt[game](encrypted).Compression,
                    Regulation = Describe(decrypt[game](encrypted)),
                    Plain = Hex(plain),
                    PlainCompression = decrypt[game](plain).Compression
                });
            }
        }
        fixtures.Json("regulations.json", cases);
    }

    private static void Rsa(Fixtures fixtures)
    {
        var tables = typeof(BinderArchive).Assembly.GetType("Andre.Formats.Util.ArchiveKeys")
            .GetFields(BindingFlags.Public | BindingFlags.Static);
        var cases = new List<object>();
        var path = Path.GetTempFileName();
        try
        {
            foreach (var table in tables)
            {
                foreach (var (name, key) in (Dictionary<string, string>)table.GetValue(null))
                {
                    // Two whole blocks and one that is cut off
                    byte[] data = [.. EncryptedBlock(key, 256), .. EncryptedBlock(key, 256, 100000), .. EncryptedBlock(key, 100)];
                    var encrypted = Hex(data);
                    File.WriteAllBytes(path, data);
                    var parallel = CryptographyUtility.DecryptRsaParallel(path, key, 2).ToArray();
                    if (!parallel.AsSpan().SequenceEqual(CryptographyUtility.DecryptRsa(path, key).ToArray()))
                        throw new InvalidOperationException("The two ways to decrypt RSA differ.");
                    data[0] = 0xFF;
                    data[1] = 0xFF;
                    File.WriteAllBytes(path, data);
                    Try(() => CryptographyUtility.DecryptRsaParallel(path, key, 2), out var error);
                    cases.Add(new { Table = table.Name, Name = name, Encrypted = encrypted, Decrypted = Hash(parallel), TooLargeError = error });
                }
            }
        }
        finally
        {
            File.Delete(path);
        }
        fixtures.Json("rsa.json", cases);
    }

    /// <summary>
    /// Data that decrypts to a block of the right size. Without the private key it can only be found by trying: about one in
    /// 200 does.
    /// </summary>
    private static byte[] EncryptedBlock(string pem, int length, int start = 0)
    {
        var key = (RsaKeyParameters)CryptographyUtility.GetKeyOrDefault(pem);
        var data = Payload("noise", length);
        data[0] = 0;
        for (int i = start;; i++)
        {
            BigEndian(data, length - 4, i);
            if (new BigInteger(1, data).ModPow(key.Exponent, key.Modulus).BitLength <= 255 * 8)
                return data;
        }
    }

    // ---- Hashes and sorting ----

    private static void Hashes(Fixtures fixtures)
    {
        string[] paths =
        [
            "", "/", "a", "/a", "\\a", "/Map/MapStudio/m10_00_00_00.MSB.dcx", @"N:\FRPG\data\É.tpf", " /spaces ", "\u00A0nbsp\u2003", "Ａｂ", "ıİI",
            "/ẞß", "Ω", "😀", "\U00010400", "地図/ア", "/a/../b", "\u200Bzero"
        ];
        const string text = "# comment\r\n/Map/A.msb\n\n  /chr/c0000.anibnd.dcx  \r\r\n #/not_a_comment\n#/comment\n/map/a.msb\n";
        var dictionaries = Enum.GetValues<BHD5.Game>().Select(game =>
        {
            var dictionary = new BhdDictionary(text, game);
            return new
            {
                Game = game,
                Paths = new[] { "/map/a.msb", "/CHR/C0000.ANIBND.DCX", "#/not_a_comment", "/comment", "" }.Select(p =>
                    new { Path = p, Found = dictionary.GetPath(dictionary.ComputeHash(p), out var found) ? found : null })
            };
        });

        var upper = new StringBuilder();
        var lower = new StringBuilder();
        for (int c = 0; c < 0x10000; c++)
        {
            if (char.IsSurrogate((char)c))
                continue;
            var lowered = ((char)c).ToString().ToLowerInvariant();
            if (lowered.Length != 1)
                throw new InvalidOperationException("A letter became more than one.");
            if (lowered[0] != c)
            {
                upper.Append((char)c);
                lower.Append(lowered);
            }
        }

        fixtures.Json("hashes.json", new
        {
            Paths = paths.Select(p => new
            {
                Path = p,
                Binder = SFUtil.FromPathHash(p),
                Bhd32 = BhdDictionary.ComputeHash(p, BHD5.Game.DarkSouls3),
                Bhd64 = BhdDictionary.ComputeHash(p, BHD5.Game.EldenRing)
            }),
            DictionaryText = text,
            Dictionaries = dictionaries,
            Upper = upper.ToString(),
            Lower = lower.ToString()
        });
    }

    private static void Sorting(Fixtures fixtures)
    {
        var random = new Random(12345);
        var cases = new List<int[]>();
        foreach (var length in new[] { 0, 1, 2, 3, 3, 3, 4, 16, 17, 18, 40, 100, 300 })
            foreach (var values in new[] { 1, 2, 3, 1000 })
                cases.Add(Enumerable.Range(0, length).Select(_ => random.Next(values)).ToArray());
        // The order that makes every pivot the second lowest left, so that sorting falls back to a heap
        var killer = new int[300];
        for (int i = 1; i <= 150; i++)
        {
            if (i % 2 == 1)
            {
                killer[i - 1] = i;
                killer[i] = 150 + i;
            }
            killer[149 + i] = 2 * i;
        }
        cases.Add(killer);
        cases.Add(killer.Select(k => k / 4).ToArray());

        fixtures.Json("sort.json", cases.Select(keys =>
        {
            var items = keys.Select((key, index) => (key, index)).ToList();
            items.Sort((a, b) => a.key.CompareTo(b.key));
            return new { Keys = keys, Order = items.Select(i => i.index).ToArray() };
        }));
    }
}
