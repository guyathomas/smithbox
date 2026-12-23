using System.Text;
using StudioCore.Memory;

namespace Smithbox.Parity;

/// <summary>
///     The addresses FreeListAllocator gives in long runs of allocations and frees. A line is <c>new capacity</c>,
///     <c>alloc size align address</c> (address -1 where it doesn't fit) or <c>free address</c>.
/// </summary>
public sealed class RendererGpuCore : IFixtureGenerator
{
    public string Crate => "sb-render";

    // The strides of InstanceData, materials, bones and scene lights, and what a bare buffer needs
    private static readonly uint[] Aligns = [96, 48, 64, 16, 4, 256, 1];

    public void Generate(Fixtures fixtures)
    {
        var random = new Random(1);
        var trace = new StringBuilder();

        // Few and large blocks, many and small ones, and a list that is nearly always full
        Run(trace, random, capacity: 1 << 20, steps: 900, maxCount: 40, allocateOf10: 6);
        Run(trace, random, capacity: 1 << 16, steps: 900, maxCount: 8, allocateOf10: 6);
        Run(trace, random, capacity: 10_000, steps: 900, maxCount: 20, allocateOf10: 8);

        fixtures.Bytes("gpu_core/free_list.txt", Encoding.ASCII.GetBytes(trace.ToString()));
    }

    private static void Run(StringBuilder trace, Random random, uint capacity, int steps, int maxCount, int allocateOf10)
    {
        var allocator = new FreeListAllocator(capacity);
        var used = new List<uint>();
        trace.Append($"new {capacity}\n");

        void Free(int index)
        {
            allocator.Free(used[index]);
            trace.Append($"free {used[index]}\n");
            used.RemoveAt(index);
        }

        for (var step = 0; step < steps; step++)
        {
            // Now and then everything goes, as when a map is unloaded, in no particular order
            if (step % 300 == 299)
            {
                while (used.Count > 0)
                {
                    Free(random.Next(used.Count));
                }
            }
            else if (used.Count == 0 || random.Next(10) < allocateOf10)
            {
                var align = Aligns[random.Next(Aligns.Length)];
                var size = align * (uint)random.Next(1, maxCount + 1);
                var fits = allocator.AlignedAlloc(size, align, out var address);
                trace.Append($"alloc {size} {align} {(fits ? address : -1)}\n");
                if (fits)
                {
                    used.Add(address);
                }
            }
            else
            {
                Free(random.Next(used.Count));
            }
        }
    }
}
