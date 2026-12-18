using System.Globalization;
using System.Text.Json.Nodes;
using Nu9ve.Format;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// nu9ve-controls-v1 §12: data/ui-format-vectors-v1.json, written by Nu9veFormat (Swift, NU9VE_WRITE_UI_VECTORS=1 swift test).
/// Numbers compare with a relative tolerance of 1e-9 (log and pow may differ in the last bit); text, exactly.
/// </summary>
public class FormatVectorsTests
{
    static JsonNode Vectors()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "data", "ui-format-vectors-v1.json"))) dir = dir.Parent;
        Assert.NotNull(dir);
        return JsonNode.Parse(File.ReadAllText(Path.Combine(dir!.FullName, "data", "ui-format-vectors-v1.json")))!;
    }

    /// <summary>Numbers, with the values that are not finite written as «NaN», «Infinity» and «-Infinity».</summary>
    static double Number(JsonNode? node) => node!.GetValueKind() == System.Text.Json.JsonValueKind.String
        ? node.GetValue<string>() switch
        {
            "NaN" => double.NaN,
            "Infinity" => double.PositiveInfinity,
            "-Infinity" => double.NegativeInfinity,
            var other => throw new FormatException(other),
        }
        : node.GetValue<double>();

    static void Close(double want, double got, string label) =>
        Assert.True(want == got || Math.Abs(want - got) <= 1e-9 * Math.Max(1, Math.Max(Math.Abs(want), Math.Abs(got))), $"{label}: {got.ToString("R", CultureInfo.InvariantCulture)}");

    [Fact]
    public void ParamsMatchTheSwiftVectors()
    {
        var parameters = Vectors()["params"]!.AsArray();
        Assert.Equal(5, parameters.Count);
        foreach (var item in parameters)
        {
            var s = item!["spec"]!;
            var spec = new ParamSpec(
                s["id"]!.GetValue<string>(), s["id"]!.GetValue<string>(), Number(s["min"]), Number(s["max"]), Number(s["step"]),
                Number(s["defaultValue"]), Number(s["origin"]), s["scale"]!.GetValue<string>() == "log" ? ValueScale.Log : ValueScale.Linear,
                s["unit"]!.GetValue<string>(), s["fractionDigits"]!.GetValue<int>(), Number(s["largeSteps"]));
            Assert.True(spec.IsValid, spec.Id);
            foreach (var c in item["cases"]!.AsArray())
            {
                var op = c!["op"]!.GetValue<string>();
                var input = Number(c["input"]);
                var label = $"{spec.Id} {op} {input.ToString("R", CultureInfo.InvariantCulture)} {c["kind"]} {c["count"]}";
                switch (op)
                {
                    case "position": Close(Number(c["number"]), spec.PositionOf(input), label); break;
                    case "value": Close(Number(c["number"]), spec.ValueAt(input), label); break;
                    case "snapped": Close(Number(c["number"]), spec.Snapped(input), label); break;
                    case "stepped":
                        var kind = ParamStepInfo.FromId(c["kind"]!.GetValue<string>());
                        Assert.NotNull(kind);
                        Close(Number(c["number"]), spec.Stepped(input, kind!.Value, c["count"]!.GetValue<int>()), label);
                        break;
                    case "isDefault": Assert.True(c["flag"]!.GetValue<bool>() == spec.IsDefault(input), label); break;
                    case "text": Assert.Equal(c["text"]!.GetValue<string>(), spec.Text(input, c["decimalSeparator"]!.GetValue<string>())); break;
                    default: Assert.Fail($"unknown op {op}"); break;
                }
            }
        }
    }

    [Fact]
    public void NumbersAndBytesMatchTheSwiftVectors()
    {
        var v = Vectors();
        foreach (var c in v["numbers"]!.AsArray())
            Assert.Equal(c!["text"]!.GetValue<string>(),
                NumberText.Format(Number(c["value"]), c["fractionDigits"]!.GetValue<int>(), c["unit"]!.GetValue<string>(), c["decimalSeparator"]!.GetValue<string>()));
        foreach (var c in v["bytes"]!.AsArray())
            Assert.Equal(c!["text"]!.GetValue<string>(), NumberText.Bytes(c["bytes"]!.GetValue<long>(), c["decimalSeparator"]!.GetValue<string>()));
    }

    [Fact]
    public void TimecodesMatchTheSwiftVectors()
    {
        foreach (var c in Vectors()["timecodes"]!.AsArray())
        {
            var seconds = Number(c!["seconds"]);
            var fps = c["framesPerSecond"];
            var got = fps is null ? Timecode.Format(seconds) : Timecode.Format(seconds, fps.GetValue<int>());
            Assert.Equal(c["text"]!.GetValue<string>(), got);
        }
    }

    [Fact]
    public void InstantsMatchTheSwiftVectors()
    {
        foreach (var c in Vectors()["instants"]!.AsArray())
        {
            var raw = c!["raw"]!.GetValue<string>();
            var got = Instant.Seconds(raw);
            if (c["seconds"] is null) { Assert.True(got is null, raw); continue; }
            Assert.NotNull(got);
            Close(Number(c["seconds"]), got!.Value, raw);
            foreach (var (zone, clock) in c["wallClock"]!.AsObject())
                Assert.True(clock!.GetValue<string>() == Instant.WallClock(got.Value, TimeZoneInfo.FindSystemTimeZoneById(zone)), $"{raw} {zone}");
        }
    }

    [Fact]
    public void ARangeIncludesItsStartAndNotItsEnd()
    {
        var range = new InstantRange(10, 20);
        Assert.True(range.IsValid);
        Assert.True(range.Contains(10));
        Assert.False(range.Contains(20));
        Assert.False(new InstantRange(20, 20).IsValid);
    }
}
