using System.Runtime.InteropServices;

namespace Memmap;

/// <summary>The C interface of memmap_core.dll (core/src/ffi.rs). JSON crosses as UTF-8 strings.</summary>
internal static partial class Native
{
    private const string Lib = "memmap_core";
    public const uint AbiVersion = 1;

    [LibraryImport(Lib)] public static partial uint mm_abi_version();
    [LibraryImport(Lib)] private static partial IntPtr mm_last_error();
    [LibraryImport(Lib)] private static partial void mm_string_free(IntPtr text);

    [LibraryImport(Lib)] public static partial IntPtr mm_collect([MarshalAs(UnmanagedType.U1)] bool split, [MarshalAs(UnmanagedType.U1)] bool demo);
    [LibraryImport(Lib)] public static partial void mm_snapshot_free(IntPtr snapshot);

    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf8)] public static partial IntPtr mm_app_new(string? settingsJson);
    [LibraryImport(Lib)] public static partial void mm_app_free(IntPtr app);
    [LibraryImport(Lib)] public static partial uint mm_app_apply_snapshot(IntPtr app, IntPtr snapshot);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf8)] public static partial uint mm_app_dispatch(IntPtr app, string actionJson);
    [LibraryImport(Lib)] [return: MarshalAs(UnmanagedType.U1)] public static partial bool mm_app_wants_split(IntPtr app);
    [LibraryImport(Lib)] private static partial IntPtr mm_app_settings_json(IntPtr app);
    [LibraryImport(Lib)] private static partial IntPtr mm_app_scene_json(IntPtr app);
    [LibraryImport(Lib)] private static partial IntPtr mm_app_panel_json(IntPtr app);

    private static string? Take(IntPtr text)
    {
        if (text == IntPtr.Zero) return null;
        try { return Marshal.PtrToStringUTF8(text); }
        finally { mm_string_free(text); }
    }

    /// <summary>The error from the last failed call on this thread.</summary>
    public static string LastError() => Take(mm_last_error()) ?? "unknown error";

    public static string SettingsJson(IntPtr app) => Take(mm_app_settings_json(app)) ?? "{}";
    public static string SceneJson(IntPtr app) => Take(mm_app_scene_json(app)) ?? throw new InvalidOperationException(LastError());
    public static string PanelJson(IntPtr app) => Take(mm_app_panel_json(app)) ?? throw new InvalidOperationException(LastError());
}

/// <summary>Effect bits returned by the core after an action (core/src/app.rs, mod effects).</summary>
[Flags]
internal enum Effects : uint
{
    None = 0,
    Scene = 1,
    Panel = 2,
    SaveSettings = 4,
    RefreshNow = 8,
    Reschedule = 16,
}
