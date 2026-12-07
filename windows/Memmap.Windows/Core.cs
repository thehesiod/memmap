using System.Text.Json.Nodes;

namespace Memmap;

/// <summary>Owns the core's view state and runs the refresh loop. Use it from the UI thread only.</summary>
internal sealed class Core : IDisposable
{
    private IntPtr _app;
    private readonly bool _demo = Environment.GetEnvironmentVariable("MEMMAP_DEMO") == "1";
    private readonly SettingsStore _store = new();
    private CancellationTokenSource _wait = new();
    private bool _wakeRequested;
    private bool _running;

    /// <summary>Raised on the UI thread with what changed.</summary>
    public event Action<Effects>? Changed;

    public Core()
    {
        var version = Native.mm_abi_version();
        if (version != Native.AbiVersion)
            throw new InvalidOperationException($"memmap_core.dll has interface {version}, the app needs {Native.AbiVersion}");
        _app = Native.mm_app_new(_store.Load());
    }

    public Scene Scene() => Json.ParseScene(Native.SceneJson(_app));

    public Panel Panel() => Json.ParsePanel(Native.PanelJson(_app));

    public void Dispatch(string type, JsonObject? fields = null)
    {
        var effects = (Effects)Native.mm_app_dispatch(_app, Json.Action(type, fields));
        Handle(effects);
    }

    private void Handle(Effects effects)
    {
        if (effects == Effects.None) return;
        if (effects.HasFlag(Effects.SaveSettings)) _store.Save(Native.SettingsJson(_app));
        if (effects.HasFlag(Effects.RefreshNow)) RefreshNow();
        else if (effects.HasFlag(Effects.Reschedule)) _wait.Cancel();
        Changed?.Invoke(effects);
    }

    public void RefreshNow()
    {
        _wakeRequested = true;
        _wait.Cancel();
    }

    public async void Start()
    {
        if (_running) return;
        _running = true;
        while (_app != IntPtr.Zero)
        {
            await RefreshOnce();
            await Idle();
        }
    }

    private async Task RefreshOnce()
    {
        _wakeRequested = false;
        var split = Native.mm_app_wants_split(_app);
        var demo = _demo;
        var (snapshot, error) = await Task.Run(() =>
        {
            var s = Native.mm_collect(split, demo);
            return (s, s == IntPtr.Zero ? Native.LastError() : null);
        });
        if (_app == IntPtr.Zero)
        {
            Native.mm_snapshot_free(snapshot);
            return;
        }
        if (error != null)
            Dispatch("setError", new JsonObject { ["message"] = error });
        else
            Handle((Effects)Native.mm_app_apply_snapshot(_app, snapshot));
    }

    private async Task Idle()
    {
        while (_app != IntPtr.Zero)
        {
            if (_wakeRequested) return;
            var settings = Json.ParseSettings(Native.SettingsJson(_app));
            _wait = new CancellationTokenSource();
            var delay = settings.Paused ? Timeout.InfiniteTimeSpan : TimeSpan.FromSeconds(settings.Interval);
            try
            {
                await Task.Delay(delay, _wait.Token);
                return;
            }
            catch (TaskCanceledException)
            {
                // Woken: by "refresh now" (handled at the top of the loop) or a new interval or pause state.
            }
        }
    }

    public void Dispose()
    {
        if (_app == IntPtr.Zero) return;
        _wait.Cancel();
        Native.mm_app_free(_app);
        _app = IntPtr.Zero;
    }
}

/// <summary>Settings as the core's JSON, in %LOCALAPPDATA%\memmap\settings.json.</summary>
internal sealed class SettingsStore
{
    private readonly string _path = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "memmap", "settings.json");

    public string? Load()
    {
        try { return File.Exists(_path) ? File.ReadAllText(_path) : null; }
        catch (IOException) { return null; }
    }

    public void Save(string json)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(_path)!);
            File.WriteAllText(_path, json);
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
