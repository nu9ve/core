using System.Globalization;
using Nu9ve.Shell;
using Xunit;

namespace Nu9ve.Core.Tests;

public class LaunchTests
{
    [Fact]
    public void ReadsTheWordAfterItsName()
    {
        string[] args = ["--page", "settings", "--skin"];
        Assert.Equal("settings", LaunchArguments.Value(args, "--page"));
        Assert.Null(LaunchArguments.Value(args, "--skin"));
        Assert.Null(LaunchArguments.Value(args, "--mode"));
        Assert.Null(LaunchArguments.Value([], "--page"));
    }

    [Theory]
    [InlineData("es-AR", "US", "es-AR")]
    [InlineData("en-US", "US", "es-US")]
    [InlineData("en-US", "ES", "es-ES")]
    [InlineData("ja-JP", "JP", "es-MX")]
    [InlineData("en-US", "", "es-MX")]
    public void SpanishKeepsThePersonsRegion(string current, string region, string expected) =>
        Assert.Equal(expected, SpanishCulture.For(CultureInfo.GetCultureInfo(current), region).Name);
}
