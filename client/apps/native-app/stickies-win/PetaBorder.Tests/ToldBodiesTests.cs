using System.Runtime.CompilerServices;
using System.Text.Json;
using PetaTypes;

namespace PetaBorder.Tests;

/// <summary>
/// The numbers of the bodies that the shell told the core, and when a field takes the body of a
/// row (ADR 104, decision 1).
/// </summary>
public sealed class ToldBodiesTests
{
    /// <summary>The file of the examples of the core, found in a folder above this file.</summary>
    internal static string RacesFile([CallerFilePath] string here = "")
    {
        for (var folder = Directory.GetParent(here); folder is not null; folder = folder.Parent)
        {
            var file = Path.Combine(folder.FullName, "tools", "shell-check", "common", "races.json");
            if (File.Exists(file))
                return file;
        }
        throw new FileNotFoundException("no tools/shell-check/common/races.json above");
    }

    // races.json の told の例（共通のテスト told-races）を、すべて回す。入力欄は、行が項目の最後の番号を伝えるときだけ、行の本文を取る。
    [Fact]
    public void Every_told_example_of_the_core_writes_the_field_only_at_the_last_number()
    {
        using var file = JsonDocument.Parse(File.ReadAllText(RacesFile()));
        var examples = file.RootElement.GetProperty("told").EnumerateArray().ToList();
        List<string> ran = [];

        foreach (var example in examples)
        {
            var id = example.GetProperty("id").GetString()!;
            var start = example.GetProperty("start");
            var item = start.GetProperty("item").GetString()!;
            var numbers = new ToldBodies();
            for (var i = 0UL; i < start.GetProperty("last").GetUInt64(); i++)
                numbers.Next(item);
            var field = start.GetProperty("field").GetString()!;

            foreach (var step in example.GetProperty("steps").EnumerateArray())
            {
                switch (step.GetProperty("by").GetString())
                {
                    case "user":
                        if (step.TryGetProperty("type", out var typed))
                        {
                            field = typed.GetString()!;
                            var number = numbers.Next(item);
                            if (step.TryGetProperty("last", out var last))
                                Assert.Equal(last.GetUInt64(), number);
                        }
                        else
                        {
                            // An undo changes the body in the core: the row of the core shows it
                            Assert.True(step.GetProperty("undo").GetBoolean(), id);
                        }
                        break;
                    case "shell":
                        var tell = step.GetProperty("tell");
                        Assert.Equal(field, tell.GetProperty("body").GetString());
                        Assert.Equal(
                            numbers.Last(tell.GetProperty("item").GetString()!),
                            tell.GetProperty("told").GetUInt64()
                        );
                        break;
                    case "core":
                        var row = step.GetProperty("row");
                        var overwrite = numbers.MayOverwrite(
                            row.GetProperty("item").GetString()!,
                            row.GetProperty("told").GetUInt64(),
                            composing: false
                        );
                        Assert.Equal(step.GetProperty("overwrite").GetBoolean(), overwrite);
                        if (overwrite)
                            field = row.GetProperty("body").GetString()!;
                        break;
                    case var by:
                        Assert.Fail($"{id}: a step by {by}");
                        break;
                }
                if (step.TryGetProperty("field", out var after))
                    Assert.Equal(after.GetString(), field);
            }
            ran.Add(id);
        }

        Assert.NotEmpty(ran);
        Assert.Equal(examples.Select(example => example.GetProperty("id").GetString()), ran);
    }

    private static Row Row(string id, ulong told = 0) => new() { Item = new Item { Id = id }, Told = told };

    // 行から消えた項目の番号は捨てられ、残った項目の番号は残る。
    [Fact]
    public void The_number_of_an_item_that_left_the_rows_goes()
    {
        var numbers = new ToldBodies();
        numbers.Follow([Row("a"), Row("b")]);
        numbers.Next("a");
        numbers.Next("b");

        numbers.Follow([Row("b", told: 1)]);

        Assert.Equal(0UL, numbers.Last("a"));
        Assert.Equal(1UL, numbers.Last("b"));
    }
}
