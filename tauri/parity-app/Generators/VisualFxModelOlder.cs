using StudioCore.Editors.FxEditor.Model;
using SoulsFormats;
using Function = SoulsFormats.FxrPropertyFunction;

namespace Smithbox.Parity.VisualFxModel;

// What the generators of DLSE and FXR1 have in common.

internal static class OlderMake
{
    /// <summary>Small ones are common, since those are the numbers of the schema's actions.</summary>
    public static int Int(Rng rng) => rng.Below(8) switch
    {
        0 => 0,
        1 => int.MaxValue,
        2 => int.MinValue,
        3 => -1,
        4 => rng.Below(100000),
        _ => rng.Below(100)
    };
}

/// <summary>Random changes of values and exits. Each gives a letter for what was done.</summary>
internal static class OlderEdit
{
    public static string Value(Rng rng, IFxValue value)
    {
        while (value is IFxWrappedValue { Inner: { } inner })
            value = inner;
        switch (value.Kind)
        {
            case FxValueKind.Curve:
                var curves = (IFxCurveValue)value;
                var (curve, letter) = Curve(rng, curves.GetCurve(), value.Components);
                curves.SetCurve(curve);
                return letter;
            case FxValueKind.IntList:
                var list = ((IFxListValue)value).GetList();
                if (rng.Below(4) != 0)
                    list.Insert(rng.Below(list.Count + 1), OlderMake.Int(rng));
                ((IFxListValue)value).SetList(list);
                return "l";
            case FxValueKind.Other:
                return "-";
        }
        var numbers = value.Get();
        for (var i = 0; i < numbers.Length; i++)
            if (rng.Below(3) != 0)
                numbers[i] = Number(rng);
        value.Set(numbers);
        return "n";
    }

    private static double Number(Rng rng) => rng.Below(20) switch
    {
        0 => 0,
        1 => 1,
        2 => 0.5,
        3 => 1.5,
        4 => -2.5,
        5 => 3e9,
        6 => -1e20,
        7 => BitConverter.UInt64BitsToDouble(0x7FF8000000000000),
        8 => -0.0,
        9 => 123456789,
        _ => (rng.Below(2000001) - 1000000) / 1000.0
    };

    private static (FxrCurve, string) Curve(Rng rng, FxrCurve curve, int components)
    {
        switch (rng.Below(7))
        {
            case 0:
                return (curve, "s");
            case 1:
                // C# leaves the value as it is then
                curve.Function = curve.Function == Function.Linear ? Function.Bezier : Function.Linear;
                return (curve, "f");
            case 2:
                curve.Loop = !curve.Loop;
                return (curve, "f");
            case 3 when curve.Keyframes.Count > 0:
                curve.Keyframes.RemoveAt(rng.Below(curve.Keyframes.Count));
                return (curve, "r");
            case 4 or 5:
                var hasTangents = rng.Below(2) == 0;
                curve.Keyframes.Insert(rng.Below(curve.Keyframes.Count + 1), new FxrKeyframe
                {
                    Position = Make.Float(rng),
                    // Too few are filled with 0
                    Value = Make.Floats(rng, rng.Below(4) == 0 ? components - 1 : components),
                    In = hasTangents ? Make.Floats(rng, components) : null,
                    Out = hasTangents ? Make.Floats(rng, components) : null
                });
                return (curve, "a");
            default:
                Edit.Tweak(rng, curve);
                return (curve, "t");
        }
    }

    public static string Exit(Rng rng, IFxEditableTransition exit)
    {
        if (rng.Below(4) == 0)
        {
            var target = rng.Below(exit.StateCount + 1);
            exit.SetTarget(target);
            return target < exit.StateCount ? "t" : "x";
        }
        var parts = new List<IFxExpression>();
        void Add(IFxExpression e)
        {
            parts.Add(e);
            foreach (var operand in e.Operands)
                Add(operand);
        }
        Add(((IFxTransition)exit).Condition);
        var part = parts[rng.Below(parts.Count)];
        // Null in the conditions that are one node
        var editable = part as IFxEditableExpression;
        switch (part.Kind)
        {
            case FxExpressionKind.Compare or FxExpressionKind.And or FxExpressionKind.Or:
                string[] operators = ["==", "!=", "<", "<=", ">", ">=", "&&", "||", "?"];
                var op = operators[rng.Below(operators.Length)];
                editable?.SetOperator(op);
                return editable?.Operators.Contains(op) == true ? "o" : "x";
            case FxExpressionKind.Constant:
                editable?.SetValue(OlderMake.Int(rng));
                return editable == null ? "x" : "c";
            case FxExpressionKind.ArgumentA or FxExpressionKind.ArgumentB:
                editable.SetArgument(OlderMake.Int(rng), OlderMake.Int(rng));
                return "a";
            default:
                return "-";
        }
    }
}

/// <summary>The parts of the model as text that both have. The Rust tests write the same.</summary>
internal static class OlderText
{
    public static string Expression(IFxExpression e) => $"{e.Kind}[{e.Operator ?? "-"} {(e.Value is { } value ? value : "-")} {e.Index} " +
        $"{string.Join(',', (e as IFxEditableExpression)?.Operators ?? [])}{string.Concat(e.Operands.Select(o => " " + Expression(o)))}]";

    public static string Exit(IFxTransition exit) =>
        $"exit {exit.TargetState} {((IFxEditableTransition)exit).StateCount} {Expression(exit.Condition)}";

    /// <summary>An action without its values.</summary>
    public static string Action(IFxAction action)
    {
        var role = action switch
        {
            IFxEffectParams list => list.ListIndex.ToString(),
            IFxPacked record => record.Kind.ToString(),
            _ => "-"
        };
        return string.Join('|', $"action {action.TypeId}", action.Name ?? "-", action.Slot ?? "-", Flag(action.IsAppearance, 'a') +
            Flag(action.HasLayout, 'l') + Flag(action.IsTyped, 't'), role,
            (action as IFxProxy)?.TargetEffect.ToString() ?? "-", string.Join(',', action.Calls.Select(c => c.TypeId)), action.Description ?? "-");
    }

    private static string Flag(bool value, char flag) => value ? flag.ToString() : "";

    public static string Value(IFxValue v)
    {
        var flags = Flag(v.IsUnknown, 'u') + Flag(v.IsStored, 's') + Flag(v.IsConverted, 'c') + Flag(v.IsColor, 'k') + Flag(v is IFxFixedCurveShape, 'f');
        var members = string.Join(',', v.EnumMembers.Select(m => $"{m.Name}={m.Value}={m.Description ?? "-"}"));
        var type = (IFxTypedValue)v;
        return string.Join('|', v.Name, v.Kind, v.Components, flags, $"{type.FileType}={type.TypeName ?? "-"}", v.Resource ?? "-",
            v.TextureType ?? "-", v.Argument ?? "-", v.Enum ?? "-", members, v.Description ?? "-", Content(v));
    }

    private static string Content(IFxValue v)
    {
        switch (v.Kind)
        {
            case FxValueKind.Curve:
                var c = (IFxCurveValue)v;
                return $"{ModelText.Curve(c.GetCurve())} factors={ModelText.Floats(c.DisplayFactors)} modifiers={string.Join(',', c.ModifierTypes)}";
            case FxValueKind.IntList:
                return $"[{string.Join(',', ((IFxListValue)v).GetList())}]";
            case FxValueKind.Other:
                if (v is FfxValueAdapter { IsArgument: true } or Fxr1ValueAdapter { IsArgument: true })
                    return $"argument {((IFxArgumentValue)v).ArgumentIndex} {string.Join(',', ((IFxArgumentValue)v).Extra)}";
                if (v is IFxCallValue { Call: { } call })
                    return $"call {call.TypeId}";
                return v is IFxWrappedValue { Inner: { } inner } wrapped ? $"{Numbers(wrapped.Factor)} * {Value(inner)}" : "-";
            default:
                return Numbers(v.Get());
        }
    }

    private static string Numbers(IEnumerable<double> numbers) =>
        string.Join(',', numbers.Select(n => double.IsNaN(n) ? "nan" : $"{BitConverter.DoubleToUInt64Bits(n):x}"));
}
