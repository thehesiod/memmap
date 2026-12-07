using System.Numerics;
using System.Text.Json.Nodes;
using System.Runtime.InteropServices;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Geometry;
using Microsoft.Graphics.Canvas.Text;
using Microsoft.Graphics.Canvas.UI.Xaml;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;
using Windows.Graphics;
using Windows.UI;
using WinRect = Windows.Foundation.Rect;

namespace Memmap;

public sealed partial class MainWindow : Window
{
    private readonly Core _core;
    private Scene? _scene;
    private Panel? _panel;
    private bool _updating;
    private readonly Dictionary<string, ToggleButton> _modeButtons = new();
    private readonly Dictionary<string, ToggleButton> _groupingButtons = new();

    private static readonly Color BoxText = Color.FromArgb(255, 17, 17, 17);
    private static readonly Color HatchColor = Color.FromArgb((byte)(0.28 * 255), 0, 0, 0);
    private static readonly CanvasTextFormat TitleFormat = new()
    {
        FontFamily = "Segoe UI", FontSize = 11, FontWeight = FontWeights.SemiBold, WordWrapping = CanvasWordWrapping.NoWrap,
    };
    private static readonly CanvasTextFormat SubtitleFormat = new()
    {
        FontFamily = "Segoe UI", FontSize = 11, WordWrapping = CanvasWordWrapping.NoWrap,
    };
    private static readonly CanvasStrokeStyle Dashed = new()
    {
        CustomDashStyle = [3f, 2f],
    };

    public MainWindow()
    {
        InitializeComponent();
        SizeWindow();
        _core = new Core();
        _core.Changed += OnCoreChanged;
        Closed += (_, _) => _core.Dispose();
        OnCoreChanged(Effects.Panel);
        _core.Start();
    }

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    private void SizeWindow()
    {
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        var scale = GetDpiForWindow(hwnd) / 96.0;
        AppWindow.Resize(new SizeInt32((int)(1200 * scale), (int)(800 * scale)));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = (int)(600 * scale);
            presenter.PreferredMinimumHeight = (int)(400 * scale);
        }
    }

    private void OnCoreChanged(Effects effects)
    {
        if (effects.HasFlag(Effects.Scene)) _scene = _core.Scene();
        if (effects.HasFlag(Effects.Panel)) UpdatePanel(_core.Panel());
        Canvas.Invalidate();
    }

    // Toolbar, breadcrumbs and details: all text and state come from the core's panel.

    private void UpdatePanel(Panel panel)
    {
        _panel = panel;
        _updating = true;
        try
        {
            SyncButtons(ModeButtons, _modeButtons, panel.Modes.Select(m => (m.Mode, m.Label, m.Help)), panel.Settings.Mode,
                key => _core.Dispatch("setMode", new JsonObject { ["mode"] = key }));
            SyncButtons(GroupingButtons, _groupingButtons, panel.Groupings.Select(g => (g.Grouping, g.Label, g.Help)),
                panel.Settings.Grouping, key => _core.Dispatch("setGrouping", new JsonObject { ["grouping"] = key }));

            IncludeCompressed.IsChecked = panel.CompressedToggle.Checked;
            IncludeCompressed.IsEnabled = panel.CompressedToggle.Enabled;
            ToolTipService.SetToolTip(IncludeCompressed, panel.CompressedToggle.Help);

            Interval.Minimum = panel.IntervalMin;
            Interval.Maximum = panel.IntervalMax;
            if (Interval.Value != panel.Settings.Interval) Interval.Value = panel.Settings.Interval;
            PauseButton.Content = panel.Settings.Paused ? "Resume" : "Pause";

            StatusText.Text = panel.Status.Text;
            StatusText.Foreground = panel.Status.IsError
                ? new SolidColorBrush(Colors.IndianRed)
                : SecondaryBrush();
            ToolTipService.SetToolTip(StatusText, panel.Status.Text);

            Loading.IsActive = !panel.HasTree;
            Loading.Visibility = panel.HasTree ? Visibility.Collapsed : Visibility.Visible;
            Breadcrumbs.ItemsSource = panel.Breadcrumbs.Select(c => c.Title).ToList();
            BuildDetails(panel);
        }
        finally
        {
            _updating = false;
        }
    }

    private static void SyncButtons(
        StackPanel host, Dictionary<string, ToggleButton> buttons, IEnumerable<(string Key, string Label, string? Help)> options,
        string selected, Action<string> onSelect)
    {
        foreach (var (key, label, help) in options)
        {
            if (!buttons.TryGetValue(key, out var button))
            {
                button = new ToggleButton { Padding = new Thickness(12, 4, 12, 5), MinWidth = 0 };
                button.Click += (_, _) => onSelect(key);
                buttons[key] = button;
                host.Children.Add(button);
            }
            button.Content = label;
            button.IsChecked = key == selected;
            ToolTipService.SetToolTip(button, help);
        }
    }

    // Theme resources come back as WinRT objects; a hard cast can throw under Native AOT.
    private static Brush SecondaryBrush() =>
        Application.Current.Resources.TryGetValue("TextFillColorSecondaryBrush", out var value) && value is Brush brush
            ? brush
            : new SolidColorBrush(Colors.Gray);

    private void BuildDetails(Panel panel)
    {
        var children = DetailsPanel.Children;
        children.Clear();
        var secondary = SecondaryBrush();
        if (panel.Details is not { } d)
        {
            children.Add(new TextBlock { Text = panel.Hint, TextWrapping = TextWrapping.Wrap, Foreground = secondary });
            return;
        }

        children.Add(new TextBlock
        {
            Text = d.Name, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true,
            FontWeight = FontWeights.SemiBold, FontSize = 16,
        });

        if (d.Process is { } p)
        {
            var line = new StackPanel { Orientation = Orientation.Horizontal };
            line.Children.Add(new TextBlock { Text = $"PID {p.Pid} · parent", Foreground = secondary, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 4, 0) });
            if (p.Ppid is int ppid && p.ParentSelectable)
            {
                var link = new HyperlinkButton { Content = ppid.ToString(), Padding = new Thickness(0), MinWidth = 0 };
                link.Click += (_, _) => _core.Dispatch("selectPid", new JsonObject { ["pid"] = ppid });
                ToolTipService.SetToolTip(link, "Select the parent process");
                line.Children.Add(link);
            }
            else
            {
                line.Children.Add(new TextBlock { Text = p.Ppid?.ToString() ?? "unknown", Foreground = secondary, VerticalAlignment = VerticalAlignment.Center });
            }
            line.Children.Add(new TextBlock { Text = $" · {p.OwnerText}", Foreground = secondary, VerticalAlignment = VerticalAlignment.Center });
            children.Add(line);

            if (!string.IsNullOrEmpty(p.Args))
            {
                children.Add(new TextBox
                {
                    Text = p.Args, IsReadOnly = true, TextWrapping = TextWrapping.Wrap, AcceptsReturn = true,
                    FontFamily = new FontFamily("Cascadia Mono, Consolas"), FontSize = 11, MaxHeight = 180,
                });
            }
        }

        var grid = new Grid { ColumnSpacing = 8, RowSpacing = 3 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        for (var i = 0; i < d.Rows.Length; i++)
        {
            var row = d.Rows[i];
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var label = new TextBlock { Text = row.Label, TextWrapping = TextWrapping.Wrap };
            var value = new TextBlock { Text = row.Value, HorizontalAlignment = HorizontalAlignment.Right };
            if (row.Tone == "up") value.Foreground = new SolidColorBrush(Colors.IndianRed);
            else if (row.Tone == "down") value.Foreground = new SolidColorBrush(Colors.SeaGreen);
            Grid.SetRow(label, i);
            Grid.SetRow(value, i);
            Grid.SetColumn(value, 1);
            grid.Children.Add(label);
            grid.Children.Add(value);
        }
        children.Add(grid);

        var footer = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, Margin = new Thickness(0, 4, 0, 0) };
        footer.Children.Add(new FontIcon { Glyph = d.Pinned ? "" : "", FontSize = 13, Foreground = secondary });
        footer.Children.Add(new TextBlock { Text = d.Footer, TextWrapping = TextWrapping.Wrap, Foreground = secondary, FontSize = 12, MaxWidth = 230 });
        children.Add(footer);
    }

    private void OnIncludeCompressedClick(object sender, RoutedEventArgs e) =>
        _core.Dispatch("setIncludeCompressed", new JsonObject { ["value"] = IncludeCompressed.IsChecked == true });

    private void OnIntervalChanged(NumberBox sender, NumberBoxValueChangedEventArgs args)
    {
        if (_updating || double.IsNaN(args.NewValue)) return;
        _core.Dispatch("setInterval", new JsonObject { ["value"] = args.NewValue });
        // Out-of-range values are refused by the core; show the value in effect.
        if (_panel != null && sender.Value != _core.Panel().Settings.Interval) sender.Value = _core.Panel().Settings.Interval;
    }

    private void OnPauseClick(object sender, RoutedEventArgs e) =>
        _core.Dispatch("setPaused", new JsonObject { ["value"] = !(_panel?.Settings.Paused ?? false) });

    private void OnRefreshNow(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        _core.RefreshNow();
    }

    private void OnBreadcrumbClicked(BreadcrumbBar sender, BreadcrumbBarItemClickedEventArgs args) =>
        _core.Dispatch("zoomTo", new JsonObject { ["depth"] = args.Index });

    // The treemap: the core lays it out and hit-tests; this only draws and forwards the pointer.

    private void OnCanvasSizeChanged(object sender, SizeChangedEventArgs e) =>
        _core.Dispatch("setViewport", new JsonObject { ["width"] = e.NewSize.Width, ["height"] = e.NewSize.Height });

    private void OnPointerMoved(object sender, PointerRoutedEventArgs e)
    {
        var p = e.GetCurrentPoint(Canvas).Position;
        _core.Dispatch("hover", new JsonObject { ["x"] = p.X, ["y"] = p.Y });
    }

    private void OnPointerExited(object sender, PointerRoutedEventArgs e) => _core.Dispatch("hoverEnd");

    private void OnTapped(object sender, TappedRoutedEventArgs e)
    {
        var p = e.GetPosition(Canvas);
        _core.Dispatch("click", new JsonObject { ["x"] = p.X, ["y"] = p.Y, ["count"] = 1 });
    }

    private void OnDoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        var p = e.GetPosition(Canvas);
        _core.Dispatch("click", new JsonObject { ["x"] = p.X, ["y"] = p.Y, ["count"] = 2 });
    }

    private static WinRect ToRect(Rect r) => new(r.X, r.Y, Math.Max(0, r.W), Math.Max(0, r.H));

    private static WinRect Inset(WinRect r, double d) =>
        new(r.X + d, r.Y + d, Math.Max(0, r.Width - 2 * d), Math.Max(0, r.Height - 2 * d));

    private static Color Rgb(double[] c) =>
        Color.FromArgb(255, (byte)Math.Round(c[0] * 255), (byte)Math.Round(c[1] * 255), (byte)Math.Round(c[2] * 255));

    private void OnDraw(CanvasControl sender, CanvasDrawEventArgs args)
    {
        if (_scene is not { } scene) return;
        var ds = args.DrawingSession;
        foreach (var box in scene.Boxes)
        {
            var r = ToRect(box.Rect);
            ds.FillRoundedRectangle(r, 2, 2, Rgb(box.Fill));
            ds.DrawRoundedRectangle(Inset(r, 0.5), 2, 2, Color.FromArgb((byte)(box.StrokeAlpha * 255), 0, 0, 0), 1);

            if (box.CompressedFraction > 0)
            {
                var h = r.Height * box.CompressedFraction;
                DrawHatch(ds, new WinRect(r.X, r.Bottom - h, r.Width, h));
            }

            if (box.Uninspected)
                ds.DrawRectangle(Inset(r, 3.5), Color.FromArgb(128, 0, 0, 0), 1, Dashed);

            if (box.Title is { } title)
            {
                using (ds.CreateLayer(1, Inset(r, 1)))
                {
                    ds.DrawText(title, (float)r.X + 3, (float)r.Y + 1, BoxText, TitleFormat);
                    if (box.Subtitle is { } subtitle)
                        ds.DrawText(subtitle, (float)r.X + 3, (float)r.Y + 14, BoxText, SubtitleFormat);
                }
            }
        }

        var accent = Application.Current.Resources.TryGetValue("SystemAccentColor", out var a) && a is Color c ? c : Color.FromArgb(255, 0, 120, 212);
        var background = Root.ActualTheme == ElementTheme.Dark ? Color.FromArgb(255, 32, 32, 32) : Color.FromArgb(255, 243, 243, 243);
        foreach (var box in scene.Boxes)
        {
            var r = ToRect(box.Rect);
            if (box.Key == _panel?.PinnedKey)
            {
                ds.DrawRectangle(Inset(r, 1.5), accent, 3);
                ds.DrawRectangle(Inset(r, 4), background, 2);
            }
            else if (box.Key == _panel?.HoverKey)
            {
                ds.DrawRectangle(Inset(r, 1), accent, 2);
            }
        }
    }

    /// <summary>Diagonal lines over the compressed part of a box, aligned to the canvas so they line up.</summary>
    private static void DrawHatch(CanvasDrawingSession ds, WinRect band)
    {
        var step = 7 * Math.Sqrt(2);
        using (ds.CreateLayer(1, band))
        {
            var start = Math.Floor((band.Left - band.Bottom) / step) * step - step;
            for (var d = start; d <= band.Right - band.Top + step; d += step)
            {
                ds.DrawLine(
                    new Vector2((float)(band.Top + d - step), (float)(band.Top - step)),
                    new Vector2((float)(band.Bottom + d + step), (float)(band.Bottom + step)),
                    HatchColor, 3);
            }
        }
    }
}
