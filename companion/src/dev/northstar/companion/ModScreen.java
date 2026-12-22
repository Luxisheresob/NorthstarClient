package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.ConfirmScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import net.minecraft.util.FormattedCharSequence;

/** Two lists: what can be installed, and what is. Each entry has one button. */
public final class ModScreen extends Screen implements Night.Look {
    static final int WIDTH = 480, BUTTON = 58;
    private static final int BAR = 28, PAGES = 15;

    private static int tab;
    private static String filter = "";
    /** What was found so far, for the question in `resultsFor`. More is added while scrolling down. */
    private static final List<JsonObject> hits = new ArrayList<>();
    private static String resultsFor = "", wrong = "";
    private static int page;
    private static long pages;

    private final Screen parent;
    private final List<Button> open = new ArrayList<>();
    /** What the launcher says about each project: waiting to be added, and already there. */
    private final Map<String, JsonObject> coming = new HashMap<>(), there = new HashMap<>();
    private Rows list;
    private Button stop, restart;
    private EditBox search;
    private int left, wide, typed = -1, request;
    private boolean loading, bar;
    private JsonObject drawn;
    private boolean drawnOnline;

    public ModScreen(Screen parent) { super(Component.literal("Mods")); this.parent = parent; }

    /** False when the game was started only for the background of the menus. */
    public static boolean offered() { return !"off".equals(System.getenv("NORTHSTAR_MODS")); }
    /** The button in the pause menu and on the title screen. */
    public static Button opener(Screen from) {
        // Another mod's list of mods is often called the same.
        return Button.builder(Component.literal(FabricLoader.getInstance().isModLoaded("modmenu") ? "Get mods" : "Mods"), b -> Minecraft.getInstance().gui.setScreen(new ModScreen(from))).bounds(from.width - 66, 6, 60, 20).tooltip(Tooltip.create(Component.literal("NorthstarClient: find mods and manage this profile"))).build();
    }

    @Override protected void init() {
        wide = Math.min(WIDTH, width - 16);
        left = (width - wide) / 2;
        int right = left + wide;
        open.clear();
        // What to look at.
        addRenderableWidget(button("Done", right - 40, 6, 40, this::onClose));
        int x = right - 40 - 8;
        String[] tabs = {"Browse", "Installed"};
        for (int i = 1; i >= 0; i--) { int n = i, w = font.width(tabs[i]) + 14; x -= w; choice(tabs[i], x, 6, w, tab == i, () -> tab = n); x -= 3; }
        // Which kind, and which words.
        x = left;
        for (int i = 0; i < 3; i++) { int n = i, w = font.width(Shop.KIND_NAMES[i]) + 14; choice(Shop.KIND_NAMES[i], x, 28, w, Shop.kind == i, () -> Shop.kind = n); x += w + 3; }
        boolean room = right - x >= 130;
        int y = room ? 28 : 48;
        search = new EditBox(font, room ? x + 5 : left, y, room ? right - x - 5 : wide, 17, Component.literal("Search"));
        search.setMaxLength(100);
        search.setHint(Component.literal(tab == 0 ? "Search Modrinth" : "Search installed"));
        search.setValue(tab == 0 ? Shop.words : filter);
        search.setResponder(t -> { if (tab == 0) { if (!t.equals(Shop.words)) { Shop.words = t; typed = 8; } } else if (!t.equals(filter)) { filter = t; fill(true); } });
        addRenderableWidget(search);

        list = addRenderableWidget(new Rows(left, y + 23, wide, height - y - 29, tab == 0 ? "Results" : "Installed"));
        stop = addRenderableWidget(button("Stop", right - 50, height - 23, 50, () -> { Shop.forget(); Shop.ask(Shop.op("stop_download"), a -> Shop.refresh()); }));
        restart = addRenderableWidget(button("Restart now", right - 80, height - 23, 80, this::restart));
        bar();
        Shop.refresh();
        fill(true);
        if (tab == 0) look();
    }
    private Button button(String t, int x, int y, int w, Runnable r) { return Button.builder(Component.literal(t), b -> r.run()).bounds(x, y, w, 17).build(); }
    private void choice(String t, int x, int y, int w, boolean on, Runnable r) {
        Button b = addRenderableWidget(button(t, x, y, w, () -> { r.run(); rebuildWidgets(); }));
        b.active = !on;
        if (on) open.add(b);
    }

    // ---- searching ----
    private String query() { return Shop.kind + "|" + Shop.words; }
    private void look() {
        typed = -1;
        if (!Shop.online() || resultsFor.equals(query()) && !hits.isEmpty()) return;
        page = 0;
        pages = 0;
        load();
    }
    /** Ask for one page. The first one replaces what is shown, the others are added to it. */
    private void load() {
        String q = query();
        int mine = ++request, wanted = page;
        JsonObject o = Shop.op("search");
        o.addProperty("source", "modrinth");
        o.addProperty("kind", Shop.KINDS[Shop.kind]);
        o.addProperty("text", Shop.words);
        o.addProperty("sort", "relevance");
        o.addProperty("page", wanted);
        loading = true;
        wrong = "";
        // What is listed for another kind must not be installed as one of these.
        if (!resultsFor.startsWith(Shop.kind + "|")) { hits.clear(); fill(true); }
        Shop.ask(o, a -> {
            if (mine != request) return;
            loading = false;
            if (wanted == 0) hits.clear();
            for (JsonElement e : Shop.list(a, "hits")) if (hits.stream().noneMatch(h -> Shop.key(h).equals(Shop.key(e.getAsJsonObject())))) hits.add(e.getAsJsonObject());
            pages = Math.min(PAGES, Shop.number(a, "pages"));
            resultsFor = q;
            fill(wanted == 0);
        }, w -> { if (mine != request) return; loading = false; if (wanted == 0) { hits.clear(); resultsFor = ""; wrong = w; fill(true); } else { pages = 0; Shop.say(false, w); } });
    }

    // ---- lists ----
    private List<JsonObject> installed() {
        List<JsonObject> out = new ArrayList<>();
        if (Shop.online()) { for (JsonElement e : Shop.list(Shop.state, "installed")) if (Shop.text(e.getAsJsonObject(), "kind").equals(Shop.KINDS[Shop.kind])) out.add(e.getAsJsonObject()); }
        else if (Shop.kind == 0) out.addAll(Shop.loaded());
        out.removeIf(o -> !matches(o));
        return out;
    }
    private static boolean matches(JsonObject o) { return (Shop.text(o, "title") + " " + Shop.text(o, "file")).toLowerCase(Locale.ROOT).contains(filter.toLowerCase(Locale.ROOT)); }

    private void fill(boolean top) {
        if (list == null) return;
        drawn = Shop.state;
        drawnOnline = Shop.online();
        coming.clear();
        there.clear();
        for (JsonElement e : Shop.pending("add")) coming.put(Shop.text(e.getAsJsonObject(), "project"), e.getAsJsonObject());
        for (JsonElement e : Shop.list(Shop.state, "installed")) there.put(Shop.text(e.getAsJsonObject(), "project"), e.getAsJsonObject());
        coming.remove("");
        there.remove("");
        List<Rows.Row> rows = new ArrayList<>();
        if (tab == 0) {
            if (!Shop.online()) { if (Shop.asked) rows.add(Rows.words("Open the NorthstarClient launcher to search and install.", Rows.SOFT, 0)); }
            else if (!wrong.isEmpty()) rows.add(Rows.words(wrong, Rows.BAD, 0));
            else if (hits.isEmpty()) rows.add(Rows.words(loading || resultsFor.isEmpty() ? "Searching" : "Nothing found for this version of Minecraft.", Rows.SOFT, 0));
            else for (JsonObject h : hits) rows.add(hit(h));
        } else {
            String failed = Shop.text(Shop.object(Shop.state, "pending"), "failed");
            if (!failed.isEmpty()) rows.add(Rows.words("The last changes were undone: " + failed + ".", Rows.BAD, 0));
            if (!Shop.online() && Shop.asked) rows.add(Rows.words("The launcher is closed, so nothing can be changed.", Rows.SOFT, 0));
            for (JsonElement e : Shop.pending("add")) { JsonObject o = e.getAsJsonObject(); if (Shop.text(o, "kind").equals(Shop.KINDS[Shop.kind]) && matches(o)) rows.add(added(o)); }
            for (JsonObject o : installed()) rows.add(item(o));
            if (rows.isEmpty()) rows.add(Rows.words(filter.isEmpty() ? "Nothing is installed here." : "Nothing matches.", Rows.SOFT, 0));
        }
        list.set(rows, 1, top);
    }

    static int write(GuiGraphicsExtractor g, Font f, String t, int x, int y, int color, int right) { if (t.isEmpty() || x + Math.min(18, f.width(t)) > right) return x; String s = Rows.fit(f, t, right - x); g.text(f, s, x, y, color); return x + f.width(s); }

    /** A picture, two lines, and a button at the right. */
    private abstract class Entry extends Rows.Row {
        final JsonObject o;
        final String title;
        Entry(JsonObject o) { this.o = o; title = Shop.text(o, "title"); }
        abstract String small();
        abstract String about();
        int color() { return Rows.SOFT; }
        /** The label of the button, or nothing. */
        abstract String label();
        abstract void press();
        boolean golden() { return false; }
        @Override int height(Font f, int w) { return 36; }
        @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) {
            Night.card(g, x, y, w, 36, false, over);
            Night.picture(g, f, x + 4, y + 4, 28, Shop.text(o, "icon"), title);
            String l = label();
            int b = x + w - 6 - BUTTON, r = l.isEmpty() ? x + w - 6 : b - 6;
            write(g, f, small(), write(g, f, title, x + 39, y + 8, Rows.TEXT, r) + 5, y + 8, Rows.DIM, r);
            write(g, f, about(), x + 39, y + 20, color(), r);
            if (plain(l)) g.centeredText(f, l, b + BUTTON / 2, y + 14, l.equals("Installed") ? Rows.GOOD : Rows.SOFT); else if (!l.isEmpty()) Night.button(g, f, l, b, y + 9, BUTTON, 18, golden(), over && mx >= b);
        }
        private boolean plain(String l) { return l.equals("Installed") || l.equals("Waiting") || l.endsWith("%"); }
        @Override void click(int x, int y, int w) { if (x >= w - 6 - BUTTON && !label().isEmpty()) tick(); else activate(); }
        @Override void tick() { String l = label(); if (!l.isEmpty() && !plain(l)) press(); }
        @Override void activate() { String p = Shop.text(o, "project"); if (p.isEmpty() || !Shop.online()) return; minecraft.gui.setScreen(new DetailScreen(ModScreen.this, o)); }
        @Override String narration() { return title + ". " + about() + ". " + label(); }
    }
    private Rows.Row hit(JsonObject h) {
        String project = Shop.text(h, "project");
        return new Entry(h) {
            @Override String small() { return "by " + Shop.text(o, "author") + (width >= 420 ? ", " + Shop.count(Shop.number(o, "downloads")) + " downloads" : ""); }
            @Override String about() { return Shop.text(o, "text"); }
            @Override String label() {
                JsonObject c = coming.get(project), t = there.get(project);
                if (c != null) return Shop.flag(c, "now") ? "Use now" : "Undo";
                if (t != null) return Shop.text(t, "queued").equals("remove") ? "Undo" : "Installed";
                return Shop.progress(Shop.key(o));
            }
            @Override boolean golden() { return !label().equals("Undo"); }
            @Override void press() {
                JsonObject c = coming.get(project), t = there.get(project);
                if (c != null) { if (Shop.flag(c, "now")) Shop.applyNow(c); else Shop.undo(c); } else if (t != null) Shop.undo(t); else Shop.install(o, null);
            }
        };
    }
    private Rows.Row added(JsonObject a) {
        boolean now = Shop.flag(a, "now");
        return new Entry(a) {
            @Override String small() { return Shop.text(o, "version"); }
            @Override String about() { return now ? "Ready to use" : Shop.kind == 0 ? "Added after a restart" : "Added when Minecraft closes"; }
            @Override int color() { return Rows.GOOD; }
            @Override String label() { return now ? "Use now" : "Undo"; }
            @Override boolean golden() { return now; }
            @Override void press() { if (now) Shop.applyNow(o); else Shop.undo(o); }
        };
    }
    private Rows.Row item(JsonObject i) {
        String queued = Shop.text(i, "queued");
        JsonArray clash = Shop.list(i, "conflicts");
        boolean bad = !clash.isEmpty() || Shop.text(i, "fit").equals("no");
        String about = switch (queued) { case "remove" -> "Removed after a restart"; case "replace" -> "Replaced after a restart"; case "enable" -> "Switched on after a restart"; default -> !clash.isEmpty() ? clash.get(0).getAsString() : !Shop.text(i, "note").isEmpty() ? Shop.text(i, "note") : Shop.online() && !Shop.flag(i, "enabled") ? "Switched off" : Shop.text(i, "file"); };
        return new Entry(i) {
            @Override String small() { return Shop.text(o, "version"); }
            @Override String about() { return about; }
            @Override int color() { return !queued.isEmpty() ? Rows.STAR : bad ? Rows.BAD : Rows.DIM; }
            @Override String label() { return Shop.text(o, "id").isEmpty() || queued.equals("replace") ? "" : queued.isEmpty() ? "Remove" : "Undo"; }
            @Override void press() { if (queued.isEmpty()) Shop.remove(o); else Shop.undo(o); }
        };
    }

    /** Mods are built into the game while it starts. So it closes, the launcher puts the changes in place, and it comes back here. */
    private void restart() {
        String back = Place.name();
        String what = "Minecraft closes" + (back.equals("your world") ? ", saves your world" : "") + " and starts again with your changes" + (back.isEmpty() ? "" : ", straight back to " + back) + ".";
        Minecraft.getInstance().gui.setScreen(new ConfirmScreen(yes -> {
            if (!yes) { Minecraft.getInstance().gui.setScreen(this); return; }
            JsonObject q = Place.here();
            q.addProperty("op", "restart");
            Shop.ask(q, a -> Minecraft.getInstance().stop(), w -> { Minecraft.getInstance().gui.setScreen(this); Shop.say(false, w); });
        }, Component.literal("Restart Minecraft?"), Component.literal(what), Component.literal("Restart now"), Component.literal("Keep playing")));
    }

    // ---- drawing ----
    /** The line at the bottom is there only while something is downloading or waiting. */
    private void bar() {
        boolean busy = Shop.busy(), offered = Shop.online() && !busy && Shop.waitingCount() > 0;
        stop.visible = busy;
        restart.visible = offered;
        bar = busy || offered;
        list.setHeight(height - list.getY() - (bar ? BAR : 6));
    }
    @Override public void tick() {
        Shop.tick();
        if (typed > 0 && --typed == 0) look();
        if (Shop.state != drawn) { boolean back = Shop.online() && !drawnOnline; fill(false); if (back && tab == 0) look(); }
        if (tab == 0 && Shop.online() && !loading && typed < 0 && page + 1 < pages && resultsFor.equals(query()) && list.nearEnd()) { page++; load(); }
        bar();
    }
    @Override public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        Night.sky(g, width, height);
        super.extractRenderState(g, mouseX, mouseY, delta);
        Night.star(g, left + 6, 14);
        write(g, font, "Mods", left + 17, 11, Rows.TEXT, left + wide);
        for (Button b : open) { Night.box(g, b.getX(), b.getY(), b.getWidth(), b.getHeight(), 0xFF2B2A3F, Rows.STAR); g.centeredText(font, b.getMessage().getString(), b.getX() + b.getWidth() / 2, b.getY() + 5, Rows.STAR); }
        if (bar) {
            JsonObject j = Shop.object(Shop.state, "job");
            int n = Shop.waitingCount(), y = height - 18;
            if (Shop.busy()) {
                double f = Shop.fraction();
                write(g, font, "Downloading", left, y - 3, Rows.TEXT, stop.getX() - 8);
                Night.progress(g, left, y + 8, stop.getX() - 8, f);
            } else write(g, font, n == 1 ? "1 change is ready" : n + " changes are ready", left, y, Rows.TEXT, restart.getX() - 8);
        }
        String note = Shop.note();
        if (note.isEmpty()) return;
        List<FormattedCharSequence> lines = font.split(Component.literal(note), wide - 16);
        int h = lines.size() * 10 + 8, y = height - (bar ? BAR : 6) - h - 2;
        g.nextStratum();
        Night.box(g, left, y, wide, h, 0xFF1F2B57, Shop.noteGood ? Rows.GOOD : Rows.BAD);
        for (FormattedCharSequence s : lines) { g.text(font, s, left + 8, y + 5, Rows.TEXT); y += 10; }
    }

    @Override protected void setInitialFocus() { if (search != null) setInitialFocus(search); }
    @Override public void onClose() { minecraft.gui.setScreen(parent); }
    @Override public boolean isPauseScreen() { return parent == null || parent.isPauseScreen(); }
}