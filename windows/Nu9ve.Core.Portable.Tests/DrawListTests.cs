using System.Text.Json;
using Nu9ve.Drawing;
using Xunit;

namespace Nu9ve.Core.Portable.Tests;

/// <summary>What a player rejects and accepts (nu9ve-draw-list-v1 §7), with <c>data/draw-list-examples-v1.json</c>.</summary>
public class DrawListTests
{
    static readonly JsonElement Examples = JsonDocument.Parse(File.ReadAllBytes(Find("data/draw-list-examples-v1.json"))).RootElement;

    static string Find(string relative)
    {
        for (var folder = new DirectoryInfo(AppContext.BaseDirectory); folder is not null; folder = folder.Parent)
            if (File.Exists(Path.Combine(folder.FullName, relative))) return Path.Combine(folder.FullName, relative);
        throw new FileNotFoundException(relative);
    }

    static float[] List(JsonElement example) => example.GetProperty("list").EnumerateArray().Select(value => (float)value.GetDouble()).ToArray();

    [Fact]
    public void EveryExampleIsAList()
    {
        var valid = Examples.GetProperty("valid").EnumerateArray().ToList();
        Assert.NotEmpty(valid);
        foreach (var example in valid)
        {
            var numbers = List(example);
            var list = new DrawList(numbers);
            Assert.Equal(numbers, list.Values.ToArray());
            // Walking it by the size of each order lands on its end, and counts what it numbers.
            int at = 0, paths = 0, gradients = 0;
            for (; (DrawOrder)(int)numbers[at] is var order and not DrawOrder.End; at += DrawList.SizeOf(numbers, at))
            {
                if (order == DrawOrder.Path) paths++;
                if (order is DrawOrder.Linear or DrawOrder.Radial) gradients++;
            }
            Assert.Equal(numbers.Length - 1, at);
            Assert.Equal((paths, gradients), (list.PathCount, list.GradientCount));
        }
    }

    [Fact]
    public void WhatIsNotAListIsRejectedWithItsProblemAndPosition()
    {
        var invalid = Examples.GetProperty("invalid").EnumerateArray().ToList();
        Assert.NotEmpty(invalid);
        foreach (var example in invalid)
        {
            var name = example.GetProperty("name").GetString();
            var error = Record.Exception(() => new DrawList(List(example)));
            var rejected = Assert.IsType<DrawListException>(error);
            Assert.Equal((name, example.GetProperty("problem").GetString(), example.GetProperty("position").GetInt32()),
                (name, rejected.Code, rejected.Position));
        }
    }

    [Theory]
    [InlineData(float.NaN)]
    [InlineData(float.PositiveInfinity)]
    [InlineData(float.NegativeInfinity)]
    public void NumbersThatAreNotFiniteAreRejected(float bad)
    {
        // JSON cannot write them, so they are not in the examples.
        Assert.Equal(DrawListProblem.BadValue, Assert.Throws<DrawListException>(() => new DrawList([4, 1, 0, 0, 1, bad, 0, 0])).Problem);
        Assert.Equal(DrawListProblem.UnknownCode, Assert.Throws<DrawListException>(() => new DrawList([bad, 0])).Problem);
        Assert.Equal(DrawListProblem.BadValue, Assert.Throws<DrawListException>(() => new DrawList([5, bad, 0])).Problem);
    }

    [Fact]
    public void TheListIsACopy()
    {
        float[] memory = [14, 0.5f, 0];
        var list = new DrawList(memory);
        memory[1] = 9;
        Assert.Equal(0.5f, list.Values[1]);
    }
}
