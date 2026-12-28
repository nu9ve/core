using Nu9ve.Stage;
using Xunit;

namespace Nu9ve.Setup.Tests;

// El disco de una escena bajo una mano: sólo juega, y sin nadie encima suena como si no estuviera.
public class StagePlatterTests
{
    const double Frame = 1 / 60.0, Full = 100 / 180.0;

    static void Run(StagePlatter record, double seconds, double motor = 0.1)
    {
        for (var t = 0.0; t < seconds; t += Frame) record.Tick(Frame, motor, Full);
    }

    [Fact]
    public void Untouched_it_turns_with_its_motor_and_the_music_keeps_its_exact_speed()
    {
        var record = new StagePlatter();
        for (var i = 0; i < 600; i++) { record.Tick(Frame, 0.1, Full); Assert.Equal(1, record.Rate); }
        Assert.Equal(0.1, record.Speed, 4);
        Assert.InRange(record.Turn, 0.95, 0.99);
    }

    [Fact]
    public void With_the_motor_off_it_comes_to_rest_and_the_music_is_not_its_business()
    {
        var record = new StagePlatter();
        Run(record, 2);
        Run(record, 4, motor: 0);
        var rest = record.Turn;
        Run(record, 1, motor: 0);
        Assert.Equal(rest, record.Turn, 4);
        Assert.Equal(1, record.Rate);
    }

    [Fact]
    public void A_touch_stops_it_and_another_one_starts_it()
    {
        var record = new StagePlatter();
        Run(record, 1);
        record.Grab(0.2);
        Run(record, 0.1);
        Assert.True(record.Release());
        Assert.True(record.Stopped);
        Run(record, 3);
        Assert.Equal(0, record.Rate);
        Assert.Equal(0, record.Speed, 3);
        record.Grab(0.7);
        Assert.True(record.Release());
        Run(record, 3);
        Assert.Equal(1, record.Rate);
        Assert.Equal(0.1, record.Speed, 3);
    }

    [Fact]
    public void Holding_it_brakes_it_and_letting_go_plays_again()
    {
        var record = new StagePlatter();
        record.Grab(0.5);
        Run(record, 1);
        Assert.Equal(0, record.Rate, 6);
        Assert.False(record.Release());
        Assert.False(record.Stopped);
        Run(record, 3);
        Assert.Equal(1, record.Rate);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(-1)]
    public void Dragging_it_plays_at_the_speed_of_the_hand_also_across_the_start_of_the_turn(int way)
    {
        var record = new StagePlatter();
        double angle = 0.95, from = record.Turn;
        record.Grab(angle);
        for (var i = 0; i < 60; i++)
        {
            angle += way * Full * Frame;
            record.Drag(angle - Math.Floor(angle));
            record.Tick(Frame, 0.1, Full);
        }
        Assert.Equal(way, record.Rate, 3);
        Assert.Equal((from + way * Full + 1) % 1, record.Turn, 3);
        Assert.False(record.Release());
        Assert.False(record.Stopped);
    }

    [Fact]
    public void A_wild_hand_does_not_run_away_with_the_music()
    {
        var record = new StagePlatter();
        record.Grab(0);
        for (var i = 1; i < 60; i++) { record.Drag(i * 0.4 % 1); record.Tick(Frame, 0.1, Full); Assert.InRange(record.Rate, -4, 4); }
    }

    [Fact]
    public void A_scratch_that_ends_where_it_started_is_not_a_touch()
    {
        var record = new StagePlatter();
        record.Grab(0.1);
        record.Drag(0.13);
        record.Drag(0.1);
        Assert.False(record.Release());
    }

    [Fact]
    public void Drag_without_grabbing_does_nothing()
    {
        var record = new StagePlatter();
        record.Drag(0.4);
        Assert.False(record.Release());
        Assert.Equal(0, record.Turn);
    }
}
