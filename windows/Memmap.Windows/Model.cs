using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace Memmap;

// The JSON the core returns. Field names match core/src/app.rs in camelCase.

internal sealed record Rect(double X, double Y, double W, double H);

internal sealed record SceneBox(
    string Key, Rect Rect, int Depth, bool IsGroup, double[] Fill, double StrokeAlpha,
    string? Title, string? Subtitle, double CompressedFraction, bool Uninspected);

internal sealed record Scene(double Width, double Height, SceneBox[] Boxes);

internal sealed record Settings(string Mode, bool IncludeCompressed, string Grouping, double Interval, bool Paused);

internal sealed record ModeOption(string Mode, string Label, string? Help);

internal sealed record GroupingOption(string Grouping, string Label, string? Help);

internal sealed record Toggle(bool Checked, bool Enabled, string? Help);

internal sealed record Status(string Text, bool IsError);

internal sealed record Crumb(string Title);

internal sealed record DetailRow(string Label, string Value, string Tone);

internal sealed record ProcessHeader(int Pid, int? Ppid, bool ParentSelectable, string OwnerText, string Args);

internal sealed record Details(string Key, string Name, ProcessHeader? Process, DetailRow[] Rows, bool Pinned, string Footer);

internal sealed record Panel(
    Settings Settings, string Platform, ModeOption[] Modes, GroupingOption[] Groupings, Toggle CompressedToggle,
    double IntervalMin, double IntervalMax, Status Status, bool HasTree, Crumb[] Breadcrumbs,
    string? HoverKey, string? PinnedKey, Details? Details, string Hint);

/// <summary>Compile-time JSON code, so the app needs no reflection and can be compiled ahead of time.</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase)]
[JsonSerializable(typeof(Scene))]
[JsonSerializable(typeof(Panel))]
[JsonSerializable(typeof(Settings))]
internal sealed partial class CoreJson : JsonSerializerContext;

internal static class Json
{
    public static Scene ParseScene(string text) => JsonSerializer.Deserialize(text, CoreJson.Default.Scene)!;
    public static Panel ParsePanel(string text) => JsonSerializer.Deserialize(text, CoreJson.Default.Panel)!;
    public static Settings ParseSettings(string text) => JsonSerializer.Deserialize(text, CoreJson.Default.Settings)!;

    public static string Action(string type, JsonObject? fields)
    {
        var action = fields ?? new JsonObject();
        action["type"] = type;
        return action.ToJsonString();
    }
}
