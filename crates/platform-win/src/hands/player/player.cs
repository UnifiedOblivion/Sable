// A stand-in for the window of a music player, for the tests and for nothing
// else. It has the ids that Apple Music's window has, and the habits that
// people who work that window have written down: lists that hold only the rows
// in sight, a button that is kept out of the plain view, menus in windows of
// their own that take the focus, a repeat button that is drawn late, a page
// that stays for a moment after another was asked for. It plays nothing and
// makes no sound: it prints what it was made to do.
//
// The songs, people and lists in it are invented.
//
// player.exe [lang=de] [lists=40] [songs=400] [page=150] [find=300]
//            [late=500] [cold=1500] [ask] [askin] [twins] [again] [noids]
//            [nostate] [stuck] [deaf] [shifts] [slow=1400] [middle]
//            [touch=search|menu|page] [moves] [menulate=1200] [asklate=900]
//            [hang=search|menu|add] [die=search|add] [button=Try_It_Free]
//            [says=Play_“{}”] [love=Suggest_Less] [less] [idle] [blank]
//            [grows=60] [shelf]
//
// What these do that is not plain: `middle` has a song far down in a list
// that is long, `moves` goes on to the next song while a playlist is read,
// `button` is what the button of a page is called and `says` the entry that
// plays a song, `love` is the name of the switch in the menu of the song that
// plays, `less` puts another switch beside it, and `idle` does nothing for the
// button of a page. `blank` has a last row in a playlist with a button and no
// words, and with `grows` a list gets so many more songs each time its end is
// in sight. `shelf` is Apple Music as it was in December 2026: a song that was
// found has a title, an artist and a mark, and no length. A menu has a window
// of its own, stays after a press, and does not open while the player is
// minimized. "_" stands for a space.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;

class Song
{
    public string Title, By, Album, Length;
    public Song(string title, string by, string album, string length)
    {
        Title = title; By = by; Album = album; Length = length;
    }
}
class List
{
    public string Id, Name;
    public List<Song> Songs = new List<Song>();
}
// A row of a list, which is made when it comes into sight.
class Item
{
    public string Name = "", Id = "";
    public Func<UIElement> Make;
    public Action Show;
    // This is what the row is called.
    public override string ToString() { return Name; }
}
// Holds only the rows in sight. Those that have left are gone.
class Rows : ListBox
{
    public Rows()
    {
        VirtualizingStackPanel.SetIsVirtualizing(this, true);
        SelectionChanged += delegate
        {
            var item = SelectedItem as Item;
            if (item != null && item.Show != null) item.Show();
        };
    }
    protected override void PrepareContainerForItemOverride(DependencyObject row, object of)
    {
        base.PrepareContainerForItemOverride(row, of);
        var item = (Item)of;
        ((ListBoxItem)row).Content = item.Make();
        if (item.Id != "") AutomationProperties.SetAutomationId(row, item.Id);
    }
}
// Kept out of the view that is meant for people.
class RawButton : Button
{
    class Peer : ButtonAutomationPeer
    {
        public Peer(Button b) : base(b) { }
        protected override bool IsControlElementCore() { return false; }
        protected override bool IsContentElementCore() { return false; }
    }
    protected override AutomationPeer OnCreateAutomationPeer() { return new Peer(this); }
}
// A question inside the window.
class Question : ContentControl
{
    class Peer : FrameworkElementAutomationPeer
    {
        public Peer(FrameworkElement e) : base(e) { }
        protected override AutomationControlType GetAutomationControlTypeCore()
        {
            return AutomationControlType.Window;
        }
        protected override string GetClassNameCore() { return "ContentDialog"; }
    }
    protected override AutomationPeer OnCreateAutomationPeer() { return new Peer(this); }
}

// The list at the side and a bar for a message. They call themselves a window
// too, and ask nothing.
class Side : ContentControl
{
    public string Kind = "SplitViewPane";
    class Peer : FrameworkElementAutomationPeer
    {
        public Peer(FrameworkElement e) : base(e) { }
        protected override AutomationControlType GetAutomationControlTypeCore()
        {
            return AutomationControlType.Window;
        }
        protected override string GetClassNameCore() { return ((Side)Owner).Kind; }
    }
    protected override AutomationPeer OnCreateAutomationPeer() { return new Peer(this); }
}

// The window that WinUI gives a menu. Only an Escape sent to the part of it
// that takes keys closes the menu.
class MenuWindow
{
    delegate IntPtr Answers(IntPtr window, uint what, IntPtr w, IntPtr l);
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Class
    {
        public uint Style;
        public Answers Answers;
        public int Extra, More;
        public IntPtr Instance, Icon, Cursor, Back;
        public string Menu, Name;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern ushort RegisterClassW(ref Class of);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr CreateWindowExW(uint ex, string kind, string title, uint style,
        int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr with);
    [DllImport("user32.dll")]
    static extern IntPtr DefWindowProcW(IntPtr window, uint what, IntPtr w, IntPtr l);
    [DllImport("user32.dll")]
    static extern bool DestroyWindow(IntPtr window);
    const string Outer = "Microsoft.UI.Content.PopupWindowSiteBridge";
    const string Inner = "InputSiteWindowClass";
    static Action escape;
    static Answers plain = DefWindowProcW, keys = Keys;
    static IntPtr Keys(IntPtr window, uint what, IntPtr w, IntPtr l)
    {
        if (what == 0x100 && (int)w == 0x1B && escape != null) escape();
        return DefWindowProcW(window, what, w, l);
    }
    IntPtr window;
    public MenuWindow(IntPtr owner, Action close)
    {
        escape = close;
        var outer = new Class { Answers = plain, Name = Outer };
        var inner = new Class { Answers = keys, Name = Inner };
        RegisterClassW(ref outer);
        RegisterClassW(ref inner);
        // Visible, without a frame, and never the active one.
        window = CreateWindowExW(0x08000000, Outer, "PopupHost", 0x90000000,
            0, 0, 8, 8, owner, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        CreateWindowExW(0, Inner, "", 0x50000000,
            0, 0, 8, 8, window, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
    }
    public void Gone() { DestroyWindow(window); }
}

class Player : Window
{
    static Dictionary<string, string> want = new Dictionary<string, string>();
    static bool Has(string what) { return want.ContainsKey(what); }
    static int Number(string what, int or)
    {
        return want.ContainsKey(what) ? int.Parse(want[what]) : or;
    }
    static bool Touch(string where)
    {
        return want.ContainsKey("touch") && want["touch"] == where;
    }
    static void Say(string text)
    {
        Console.Out.WriteLine(text);
        Console.Out.Flush();
    }
    static string Word(string en, string de)
    {
        return want.ContainsKey("lang") && want["lang"] == "de" ? de : en;
    }
    // The name that was given for a part, else its own.
    static string Given(string what, string own)
    {
        return want.ContainsKey(what) ? want[what].Replace('_', ' ') : own;
    }
    // Hangs, or is gone, at this place.
    static void Fails(string where)
    {
        if (want.ContainsKey("hang") && want["hang"] == where)
            System.Threading.Thread.Sleep(90000);
        if (want.ContainsKey("die") && want["die"] == where) Environment.Exit(0);
    }
    static void After(int ms, Action what)
    {
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(ms) };
        timer.Tick += delegate { timer.Stop(); what(); };
        timer.Start();
    }
    static T Id<T>(T part, string id) where T : FrameworkElement
    {
        if (!Has("noids")) AutomationProperties.SetAutomationId(part, id);
        return part;
    }
    static T Called<T>(T part, string name) where T : FrameworkElement
    {
        AutomationProperties.SetName(part, name);
        return part;
    }

    List<List> lists = new List<List>();
    List<Song> all = new List<Song>();
    Song now;
    HashSet<Song> loved = new HashSet<Song>();
    int turn = 0;
    ListBox side = new Rows();
    ContentControl page = new ContentControl();
    TextBox box = new TextBox { Width = 260 };
    TextBlock title = new TextBlock(), by = new TextBlock();
    Slider place = new Slider { Minimum = 0, Maximum = 0, Width = 200 };
    Button dismiss = new Button { Content = " ", Visibility = Visibility.Collapsed };
    ContextMenu open;
    Grid root = new Grid();

    void Play(Song song, string how)
    {
        now = song;
        title.Text = song.Title;
        by.Text = song.By + " — " + song.Album;
        var parts = song.Length.Split(':');
        place.Maximum = int.Parse(parts[0]) * 60 + int.Parse(parts[1]);
        place.Value = 0;
        Say("playing " + song.Title + " | " + song.By + " | " + song.Album + " | " + how);
    }

    // ---- Menus ----

    void Show(ContextMenu menu, UIElement at)
    {
        Fails("menu");
        if (Has("shelf") && WindowState == WindowState.Minimized)
        {
            Say("no menu");
            return;
        }
        if (!Has("menulate")) { Up(menu, at); return; }
        After(Number("menulate", 1200), delegate { Up(menu, at); });
    }
    void Up(ContextMenu menu, UIElement at)
    {
        menu.PlacementTarget = at;
        menu.Placement = PlacementMode.Bottom;
        var own = !Has("shelf") ? null : new MenuWindow(
            new WindowInteropHelper(this).Handle, delegate { menu.IsOpen = false; });
        menu.Closed += delegate
        {
            dismiss.Visibility = Visibility.Collapsed;
            if (open == menu) open = null;
            if (own != null) own.Gone();
            Say("menu closed");
        };
        open = menu;
        if (own == null) dismiss.Visibility = Visibility.Visible;
        else menu.StaysOpen = true;
        menu.IsOpen = true;
        Say("menu open");
        if (Touch("menu")) After(60, delegate { menu.IsOpen = false; });
    }
    MenuItem Entry(string name, Action what)
    {
        var entry = new MenuItem { Header = name };
        entry.Click += delegate
        {
            // A menu of this kind stays when no pointer has pressed it.
            if (open != null && !Has("shelf")) open.IsOpen = false;
            if (what != null) what();
        };
        entry.StaysOpenOnClick = Has("shelf");
        return entry;
    }
    void Add(Song song, List list)
    {
        Fails("add");
        if (Has("deaf")) { Say("ignored"); return; }
        if (list.Songs.Contains(song) && Has("asklate"))
        {
            After(Number("asklate", 900), delegate { Ask("Already in the playlist"); });
            return;
        }
        if (list.Songs.Contains(song) && Has("again"))
        {
            Ask(Word("Already in the playlist", "Schon in der Playlist"));
            return;
        }
        list.Songs.Add(song);
        Say("added " + song.Title + " | " + list.Name + " | " + list.Id);
    }
    // Below the entries for the song: one that shares it, and one with every
    // playlist, in the order Apple's menu has them.
    void More(ContextMenu menu, Song song, List of)
    {
        var share = Entry(Word("Share", "Teilen"), null);
        share.Items.Add(Entry(Word("Copy Link", "Link kopieren"), delegate { Say("shared"); }));
        share.Items.Add(Entry("Gym", delegate { Say("shared with Gym"); }));
        menu.Items.Add(share);
        // In Dutch it is called by no word that others have.
        var dutch = want.ContainsKey("lang") && want["lang"] == "nl";
        var add = Entry(dutch ? "Toevoegen aan afspeellijst"
            : Word("Add to Playlist", "Zur Playlist hinzufügen"), null);
        Action fill = delegate
        {
            add.Items.Add(Entry(Word("New Playlist", "Neue Playlist"),
                delegate { Say("new list"); }));
            foreach (var list in lists)
            {
                var to = list;
                add.Items.Add(Entry(list.Name, delegate { Add(song, to); }));
            }
        };
        // It opens at once and is empty until the playlists are known.
        if (Has("slow"))
        {
            var once = false;
            add.Items.Add(new Separator());
            add.SubmenuOpened += delegate
            {
                if (once) return;
                once = true;
                After(Number("slow", 1400), fill);
            };
        }
        else fill();
        menu.Items.Add(add);
        if (of != null)
        {
            var remove = Entry(Word("Remove from Playlist", "Aus Playlist entfernen"), delegate
            {
                of.Songs.Remove(song);
                Say("removed " + song.Title + " | " + of.Name);
                Open(of);
            });
            menu.Items.Add(Id(remove, "RemoveFromPlaylist"));
        }
        menu.Items.Add(Entry(
            Word("Delete “" + song.Title + "” from Library", "„" + song.Title + "“ löschen"),
            delegate { Say("DELETED"); }));
        if (Touch("menu"))
        {
            // The player can try Add before Share. Dismiss either submenu on
            // opening, even if the dispatcher's 60 ms timer has not run yet.
            share.SubmenuOpened += delegate { menu.IsOpen = false; };
            add.SubmenuOpened += delegate { menu.IsOpen = false; };
        }
    }

    // ---- Pages ----

    FrameworkElement Line(params string[] texts)
    {
        var line = new StackPanel { Orientation = Orientation.Horizontal };
        foreach (var text in texts)
            line.Children.Add(new TextBlock { Text = text, Margin = new Thickness(4) });
        return line;
    }
    Item Row(Song song, List of)
    {
        return new Item { Make = delegate { return RowOf(song, of); } };
    }
    UIElement RowOf(Song song, List of)
    {
        var name = shifted ? "Somewhere Else" : song.Title;
        var shelf = Has("shelf") && of == null;
        var line = (StackPanel)(shelf ? Line(name, song.By)
            : Line(name, song.By, song.Album, song.Length));
        // The pictures on the buttons are signs of a font.
        var start = Called(new Button { Content = "\uE768" }, "");
        start.Click += delegate { Say("the small button"); };
        line.Children.Insert(0, start);
        var more = Called(new Button { Content = "\uE712" }, Word("More", "Mehr"));
        more.Click += delegate
        {
            var menu = new ContextMenu();
            var play = Given("says", Word("Play “{}”", "„{}“ wiedergeben"));
            menu.Items.Add(Entry(play.Replace("{}", song.Title),
                delegate { Play(song, "menu"); }));
            menu.Items.Add(Entry(Word("Play Next", "Als Nächstes wiedergeben"),
                delegate { Say("next " + song.Title); }));
            More(menu, song, of);
            Show(menu, more);
        };
        line.Children.Add(more);
        if (!shelf) return line;
        return Id(new UserControl { Content = line }, "TrackLockupShelfContent");
    }
    ListBox Songs(string name, string under, List<Song> songs, List of)
    {
        var list = new Rows();
        list.Items.Add(new Item
        {
            Name = name + ", " + under,
            Make = delegate
            {
                var head = (StackPanel)Line(name, under);
                var play = Id(Called(new Button { Content = "\uE768" },
                    Given("button", Word("Play", "Wiedergabe"))), "PlayButtonElement");
                play.Click += delegate
                {
                    Say("pressed the button of the page");
                    if (Has("idle")) return;
                    if (songs.Count > 0) Play(songs[0], "all of " + name);
                };
                head.Children.Add(play);
                return head;
            }
        });
        var shown = 0;
        Action more = delegate
        {
            foreach (var song in songs.Skip(shown).Take(Number("grows", songs.Count)).ToList())
            {
                list.Items.Add(Row(song, of));
                shown++;
            }
        };
        more();
        if (Has("grows"))
        {
            var comes = false;
            list.AddHandler(ScrollViewer.ScrollChangedEvent, new ScrollChangedEventHandler(
                delegate(object from, ScrollChangedEventArgs at)
                {
                    var end = at.VerticalOffset + at.ViewportHeight >= at.ExtentHeight - 0.5;
                    if (!end || comes || shown >= songs.Count) return;
                    comes = true;
                    After(120, delegate { comes = false; more(); });
                }));
        }
        if (Has("blank") && of != null)
            list.Items.Add(new Item
            {
                Make = delegate
                {
                    return Called(new Button { Content = "\uE710" }, Word("Add Music", "Musik hinzufügen"));
                }
            });
        return list;
    }
    int asked = 0;
    void Open(List list)
    {
        Say("opens " + list.Name + " | " + list.Id);
        if (Has("moves"))
            After(100, delegate { if (now == all[0]) Play(all[5], "next in the queue"); });
        var turn = ++asked;
        After(Number("page", 150), delegate
        {
            // Another page was asked for meanwhile.
            if (turn != asked) return;
            page.Content = Songs(list.Name, Word("Updated today", "Heute aktualisiert"),
                list.Songs, list);
            Say("shows " + list.Name);
        });
    }
    void OpenAlbum(string album)
    {
        Say("opens album " + album);
        var turn = ++asked;
        After(Number("page", 150), delegate
        {
            if (turn != asked) return;
            var songs = all.Where(s => s.Album == album).ToList();
            page.Content = Songs(album, songs[0].By, songs, null);
        });
    }
    void OpenBy(string name)
    {
        Say("opens artist " + name);
        var turn = ++asked;
        After(Number("page", 150), delegate
        {
            if (turn != asked) return;
            page.Content = Songs(name, Word("Artist", "Künstler"),
                all.Where(s => s.By == name).ToList(), null);
        });
    }
    // A heading with the rows below it, which stand inside of it.
    Item Part(string name, IEnumerable<Item> rows)
    {
        return new Item
        {
            Name = name,
            Make = delegate
            {
                var inner = new Rows();
                foreach (var row in rows) inner.Items.Add(row);
                var part = new StackPanel();
                part.Children.Add(new TextBlock { Text = name });
                part.Children.Add(inner);
                return part;
            }
        };
    }
    Item Card(string name, string under, Action show)
    {
        return new Item { Make = delegate { return Line(name, under); }, Show = show };
    }
    bool shifted;
    static IEnumerable<TextBlock> Texts(DependencyObject of)
    {
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(of); i++)
        {
            var part = VisualTreeHelper.GetChild(of, i);
            if (part is TextBlock) yield return (TextBlock)part;
            foreach (var text in Texts(part)) yield return text;
        }
    }
    void Search(string text)
    {
        Say("searches " + text);
        Fails("search");
        if (Touch("search"))
            After(120, delegate { box.Text = "words of the person"; });
        var words = text.ToLowerInvariant().Split(' ').Where(w => w != "").ToList();
        var found = all.Where(s => words.All(
            w => (s.Title + " " + s.By + " " + s.Album).ToLowerInvariant().Contains(w))).ToList();
        var turn = ++asked;
        After(Number("find", 300), delegate
        {
            if (turn != asked) return;
            var results = new Rows();
            page.Content = results;
            if (found.Count == 0)
            {
                page.Content = new TextBlock { Text = Word("No Results", "Keine Ergebnisse") };
                Say("found nothing");
                return;
            }
            var by = found.Select(s => s.By).Distinct().Where(
                b => words.All(w => b.ToLowerInvariant().Contains(w))).ToList();
            var albums = found.Select(s => s.Album).Distinct().ToList();
            if (by.Count > 0)
                results.Items.Add(Part(Word("Artists", "Künstler"), by.Select(
                    b => Card(b, Word("Artist", "Künstler"), delegate { OpenBy(b); }))));
            // The songs come a moment later than what stands above them.
            After(120, delegate
            {
                if (turn != asked) return;
                results.Items.Add(Part(Word("Albums", "Alben"), albums.Select(
                    a => Card(a, found.First(s => s.Album == a).By, delegate { OpenAlbum(a); }))));
                results.Items.Add(Part(Word("Songs", "Titel"), found.Take(30).Select(
                    s => Row(s, null)).ToList()));
                Say("found " + found.Count);
            });
            if (Has("shifts"))
                After(1800, delegate
                {
                    // The rows are given to other songs.
                    shifted = true;
                    foreach (var part in Texts(results))
                        if (all.Any(s => s.Title == part.Text)) part.Text = "Somewhere Else";
                    Say("shifted");
                });
        });
    }

    // ---- Questions ----

    void Ask(string text)
    {
        Say("asks");
        root.Children.Add(Called(new Question
        {
            Content = new Button { Content = text },
            Background = Brushes.White,
            Width = 300,
            Height = 100
        }, text));
    }

    FrameworkElement Bar()
    {
        var bar = new StackPanel { Orientation = Orientation.Horizontal, Height = 40 };
        var play = Id(Called(new Button { Content = "\uE768" }, Word("Play", "Wiedergabe")),
            "TransportControl_PlayPauseStop");
        play.Click += delegate { Say("the button of the bar"); };
        var shuffle = Id(Called(new ToggleButton { Content = "\uE8B1" },
            Word("Shuffle", "Zufällig")), "ShuffleButton");
        shuffle.Click += delegate { Say("shuffle " + shuffle.IsChecked); };
        var marks = new[] { "\uF5E7", "\uE8EE", "\uE8ED" };
        var names = new[] {
            Word("Do Not Repeat", "Nicht wiederholen"),
            Word("Repeat All", "Alle wiederholen"),
            Word("Repeat One", "Einen wiederholen") };
        var repeat = Id(new Button(), "RepeatButton");
        Action draw = delegate
        {
            repeat.Content = Has("nostate") ? "?" : marks[turn];
            Called(repeat, Has("nostate") ? "Loop" : names[turn]);
        };
        draw();
        repeat.Click += delegate
        {
            Say("repeat pressed");
            if (Has("stuck")) return;
            turn = (turn + 1) % 3;
            After(Number("late", 500), draw);
        };
        var menu = Id(Called(new Button { Content = "\uE712" }, Word("More", "Mehr")),
            "ActionButton");
        menu.Click += delegate
        {
            var list = new ContextMenu();
            if (Has("less"))
            {
                var less = Entry("Suggest Less", null);
                less.IsCheckable = true;
                less.Click += delegate { Say("suggest less " + less.IsChecked); };
                list.Items.Add(less);
            }
            var love = Entry(Given("love", Word("Favourite", "Favorit")), null);
            love.IsCheckable = true;
            love.IsChecked = loved.Contains(now);
            love.Click += delegate
            {
                if (love.IsChecked) loved.Add(now); else loved.Remove(now);
                Say("favourite " + love.IsChecked);
            };
            list.Items.Add(love);
            More(list, now, null);
            Show(list, menu);
        };
        place.ValueChanged += delegate { Say("at " + (int)place.Value); };
        foreach (UIElement part in new UIElement[] {
            play, shuffle, repeat, title, by, Id(place, "LCDScrubber"), menu })
            bar.Children.Add(part);
        return Id(new UserControl { Content = bar }, "TransportBar");
    }
    void Fill()
    {
        var top = new StackPanel { Orientation = Orientation.Horizontal };
        var go = Id(Called(new RawButton { Content = "\uE721" }, Word("Search", "Suchen")),
            "QueryButton");
        go.Click += delegate { Search(box.Text); };
        top.Children.Add(Id(Called(box, Word("Search", "Suchen")), "TextBox"));
        top.Children.Add(go);
        dismiss.Click += delegate { if (open != null) open.IsOpen = false; };
        // It closes with a click beside it, as every menu does.
        top.Children.Add(Id(dismiss, "Light Dismiss"));

        side.Width = 200;
        var ids = !Has("noids");
        side.Items.Add(new Item
        {
            Name = Word("Home", "Start"),
            Id = ids ? "IKIND:eHome" : "",
            Make = delegate { return new TextBlock { Text = Word("Home", "Start") }; }
        });
        foreach (var list in lists)
        {
            var shown = list;
            side.Items.Add(new Item
            {
                Name = list.Name,
                Id = ids ? "ID:" + list.Id + ",IKIND:ePlaylist" : "",
                Make = delegate { return new TextBlock { Text = shown.Name }; },
                Show = delegate { Open(shown); }
            });
        }
        side.SelectedIndex = 0;

        // What comes next, as rows that nobody has searched for.
        var queue = Id(new Rows { Width = 200 }, "PlayQueueListView");
        queue.Items.Add(new Item
        {
            Make = delegate { return Line("Blue Harbour", "Somebody Else", "2:22"); }
        });

        var whole = new DockPanel();
        var bar = Bar();
        DockPanel.SetDock(bar, Dock.Top);
        DockPanel.SetDock(top, Dock.Top);
        var pane = Id(new Side { Content = side }, "PaneRoot");
        DockPanel.SetDock(pane, Dock.Left);
        DockPanel.SetDock(queue, Dock.Right);
        var news = new Side { Kind = "Microsoft.UI.Xaml.Controls.InfoBar", Height = 4 };
        DockPanel.SetDock(news, Dock.Top);
        foreach (UIElement part in new UIElement[] { bar, top, news, pane, queue, page })
            whole.Children.Add(part);
        page.Content = new TextBlock { Text = Word("Listen Now", "Jetzt hören") };
        root.Children.Add(whole);
        Play(all[0], "at the start");
        if (Touch("page"))
            side.SelectionChanged += delegate
            {
                if (side.SelectedIndex != 2) After(40, delegate { side.SelectedIndex = 2; });
            };
    }
    void Songs()
    {
        Action<string, string, string, string> song =
            (title, by, album, length) => all.Add(new Song(title, by, album, length));
        song("Quiet Engine", "Ada Quill", "Paper Boats", "2:58");
        song("Blue Harbour (Live)", "The Lanterns", "Live at the Pier", "5:41");
        song("Blue Harbour", "The Lanterns", "Night Ferries", "3:05");
        song("Blue Harbour (Club Remix)", "The Lanterns", "Remixes", "6:12");
        song("Blue Harbour", "Ada Quill", "Paper Boats", "4:00");
        song("Night Ferries", "The Lanterns", "Night Ferries", "4:20");
        song("Buy Me a Moon", "The Lanterns", "Night Ferries", "3:33");
        for (int i = 1; i <= Number("songs", 12); i++)
            song("Song " + i.ToString("000"), "Many Hands", "Counting", "1:" + (i % 60).ToString("00"));
        var names = new List<string> { "Gym", "K-Pop", "Roadtrip 2024" };
        if (Has("twins")) names.Add("Gym");
        for (int i = 1; i <= Number("lists", 0); i++) names.Add("List " + i.ToString("00"));
        if (Has("lists")) names.Add("Zebra Crossing");
        for (int i = 0; i < names.Count; i++)
            lists.Add(new List { Id = "p" + i, Name = names[i] });
        foreach (var s in all.Where(s => s.By == "Many Hands")) lists[0].Songs.Add(s);
        lists[1].Songs.Add(all[0]);
        if (Has("middle")) lists[0].Songs.Insert(lists[0].Songs.Count / 2, all[5]);
    }
    Player()
    {
        Title = "Stand-in";
        Width = 1100;
        Height = 700;
        ShowActivated = false;
        Content = root;
        Songs();
        Loaded += delegate
        {
            After(Number("cold", 0), delegate
            {
                Fill();
                if (Has("ask")) Ask(Word("Sign In", "Anmelden"));
                if (Has("askin"))
                    new Window { Owner = this, Title = "Sign In", ShowActivated = false }.ShowDialog();
            });
            var wait = Has("cold") ? 0 : 100;
            After(wait, delegate { Say("hwnd=" + new WindowInteropHelper(this).Handle); });
        };
    }
    [STAThread]
    static void Main(string[] args)
    {
        foreach (var arg in args)
        {
            var at = arg.IndexOf('=');
            want[at < 0 ? arg : arg.Substring(0, at)] = at < 0 ? "" : arg.Substring(at + 1);
        }
        new Application().Run(new Player());
    }
}
