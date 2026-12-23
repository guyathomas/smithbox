undef $/; $_=<STDIN>;
s|        var seeds = Environment|        if (Environment.GetEnvironmentVariable("HAND") == "1")
        {
            _random = new Random(1);
            foreach (var one in Hand())
            {
                var temp = Directory.CreateTempSubdirectory("SoundRandom").FullName;
                try { File.WriteAllText(Path.Join(output, one.Name + ".json"), JsonSerializer.Serialize(Run(one, temp), Json)); }
                catch (Exception e) { Console.WriteLine(\$"SEED {one.Name}: {e}"); }
                finally { Directory.Delete(temp, true); }
            }
            return;
        }
        var seeds = Environment|;
s|            for \(int i = random.Next\(1, 7\); i > 0; i--\)\r?\n            \{|            var script = Scripts.TryGetValue(one.Name, out var rows) ? rows[round] : null;
            for (int i = 0, all = script?.Length ?? random.Next(1, 7); i < all; i++)
            {
                if (script != null && script[i].StartsWith("write"))
                {
                    var p = script[i].Split('\|');
                    File.WriteAllBytes(Path.Join(temp, p[1]), Convert.FromBase64String(p[2]));
                    ops.Add(script[i]);
                    continue;
                }|;
s|(var kind = random.Next\(10\) switch[^;]*;)|$1\n                if (script != null) kind = script[i].Split('\|')[0];|;
s|(var path = paths\[random.Next\(paths.Length\)\];)|$1\n                if (script != null) path = script[i].Split('\|')[1];|;
s|(var index = random.Next\(bank.Entries.Count\);)|$1\n                if (script != null) index = int.Parse(script[i].Split('\|')[2]);|;
print;
