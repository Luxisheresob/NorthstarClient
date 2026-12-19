package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.function.IntConsumer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.CycleButton;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.ConfirmScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;

/** Find mods, look at the installed ones, and see what waits for a restart. */
public final class ModScreen extends Screen {
    private static final String[][] CATEGORIES = {
        {"optimization", "utility", "library", "decoration", "adventure", "technology", "magic", "mobs", "storage", "worldgen", "social", "equipment"},
        {"simplistic", "realistic", "themed", "vanilla-like", "tweaks", "utility", "gui", "audio"},
        {"fantasy", "realistic", "semi-realistic", "vanilla-like", "low", "high"}};
    private static final String[] SORTS = {"relevance", "downloads", "updated", "newest"}, SORT_NAMES = {"Best match", "Most downloaded", "Recently updated", "Newest"};

    private static int tab;
    private static JsonObject results;
    private static String resultsFor = "", wrong = "";
    private static List<String> curatedCategories = List.of();

    private final Screen parent;
    private Rows list, side;
    private Button act, visible, clear, before, after, stop, cancelAll, restart;
    private EditBox search;
    private int sideX, typed = -1, request;
    private boolean loading, wide;
    private JsonObject drawn;
    private boolean drawnOnline;

    public ModScreen(Screen parent) { super(Component.literal("Mods")); this.parent = parent; }

    /** False when the game was started only for the background of the menus. */
    public static boolean offered() { return !"off".equals(System.getenv("NORTHSTAR_MODS")); }
    /** The button in the pause menu and on the title screen. */
    public static Button opener(Screen from) {
        return Button.builder(Component.literal("Mods"), b -> Minecraft.getInstance().gui.setScreen(new ModScreen(from))).bounds(from.width - 66, 6, 60, 20).tooltip(Tooltip.create(Component.literal("NorthstarClient: find mods and manage this profile"))).build();
    }

    @Override protected void init() {
        wide = width >= 420;
        int panel = wide ? Math.max(118, Math.min(190, width * 28 / 100)) : 0;
        sideX = wide ? width - 8 - panel : width - 8;
        int right = wide ? sideX - 6 : width - 8;

        // First line: what to look at.
        addRenderableWidget(button("Done", width - 8 - 44, 5, 44, this::onClose));
        int x = width - 8 - 44 - 6;
        String[] tabs = wide ? new String[]{"Find", "Installed"} : new String[]{"Find", "Installed", "Pending"};
        if (wide && tab == 2) tab = 0;
        for (int i = tabs.length - 1; i >= 0; i--) {
            int n = i, w = font.width(tabs[i]) + 16;
            x -= w;
            Button b = button(tabs[i], x, 5, w, () -> { tab = n; rebuildWidgets(); });
            b.active = tab != i;
            addRenderableWidget(b);
            x -= 2;
        }

        // Second line: what to search for.
        int y = 26;
        if (tab != 2) {
            boolean find = tab == 0;
            int kindW = 88, sourceW = find ? 104 : 0;
            int w = width - 16 - kindW - 4 - (find ? sourceW + 4 : 0);
            search = new EditBox(font, 8, y, w, 16, Component.literal("Search"));
            search.setMaxLength(100);
            search.setHint(Component.literal(find ? "Search" : "Filter the installed list"));
            search.setValue(find ? Shop.words : filter);
            search.setResponder(t -> { if (tab == 0) { if (!t.equals(Shop.words)) { Shop.words = t; Shop.page = 0; typed = 8; } } else if (!t.equals(filter)) { filter = t; fill(true); } });
            addRenderableWidget(search);
            addRenderableWidget(cycle(8 + w + 4, y, kindW, "Kind", Shop.KIND_NAMES, Shop.kind, v -> { Shop.kind = v; Shop.category = ""; Shop.page = 0; rebuildWidgets(); }));
            if (find) addRenderableWidget(cycle(width - 8 - sourceW, y, sourceW, "Source", new String[]{"Modrinth", "OneClient Curated"}, Shop.source, v -> { Shop.source = v; Shop.category = ""; Shop.page = 0; rebuildWidgets(); }));
            y += 20;
            // Third line: narrowing down, and ticking.
            int cx = 8;
            if (find) {
                List<String> keys = new ArrayList<>(List.of(""));
                if (Shop.source == 0) keys.addAll(List.of(CATEGORIES[Shop.kind])); else keys.addAll(curatedCategories);
                String[] names = keys.stream().map(k -> k.isEmpty() ? "All categories" : k.substring(0, 1).toUpperCase(Locale.ROOT) + k.substring(1)).toArray(String[]::new);
                addRenderableWidget(cycle(cx, y, 92, "Category", names, Math.max(0, keys.indexOf(Shop.category)), v -> { Shop.category = keys.get(v); Shop.page = 0; look(false); }));
                cx += 96;
                if (Shop.source == 0) addRenderableWidget(cycle(cx, y, 92, "Order", SORT_NAMES, Shop.sort, v -> { Shop.sort = v; Shop.page = 0; look(false); }));
                else addRenderableWidget(button("Refresh list", cx, y, 92, () -> look(true)));
            }
            int bw = font.width("Clear selection") + 8, vw = font.width("Select visible") + 8;
            // Small windows get one more line.
            if (find && 8 + 188 + 4 + vw + 2 + bw > right) y += 20;
            clear = addRenderableWidget(button("Clear selection", right - bw, y, bw, () -> { if (tab == 0) Shop.picks().clear(); else Shop.removals.clear(); fill(false); }));
            visible = addRenderableWidget(button("Select visible", right - bw - 2 - vw, y, vw, this::selectVisible));
            y += 20;
        }

        int bottom = height - 26;
        list = addRenderableWidget(new Rows(8, y, right - 8, bottom - y, tab == 0 ? "Results" : tab == 1 ? "Installed" : "Pending changes"));
        if (wide) side = addRenderableWidget(new Rows(sideX + 4, 46 + 24, panel - 8, bottom - 70 - 44, "Pending changes"));
        else side = tab == 2 ? list : null;

        // Last line: the action for what is ticked.
        if (tab != 2) {
            act = addRenderableWidget(button("", right - 130, height - 22, 130, this::act));
            if (tab == 0) {
                after = addRenderableWidget(button(">", right - 130 - 20, height - 22, 16, () -> { Shop.page++; look(false); }));
                before = addRenderableWidget(button("<", right - 130 - 78, height - 22, 16, () -> { Shop.page--; look(false); }));
            }
        }
        int px = wide ? sideX + 4 : width - 8 - 108, pw = wide ? panel - 8 : 108;
        cancelAll = addRenderableWidget(button("Cancel all", px, height - 22, pw, () -> Shop.ask(Shop.op("cancel_all"), a -> { Shop.say(true, "Nothing is pending any more."); Shop.refresh(); })));
        stop = addRenderableWidget(button("Stop download", px, height - 22, pw, () -> Shop.ask(Shop.op("stop_download"), a -> Shop.refresh())));
        restart = addRenderableWidget(button("Restart now", wide ? px : px - 4 - 92, wide ? height - 42 : height - 22, wide ? pw : 92, this::restart));
        if (!wide && tab != 2) { cancelAll.visible = stop.visible = false; restart.visible = false; }

        Shop.refresh();
        fill(true);
        if (tab == 0 && Shop.online()) look(false);
    }
    private static String filter = "";

    private Button button(String t, int x, int y, int w, Runnable r) { return Button.builder(Component.literal(t), b -> r.run()).bounds(x, y, w, 16).build(); }
    private CycleButton<Integer> cycle(int x, int y, int w, String name, String[] values, int now, IntConsumer change) {
        List<Integer> all = new ArrayList<>();
        for (int i = 0; i < values.length; i++) all.add(i);
        return CycleButton.<Integer>builder(i -> Component.literal(values[i]), Math.min(now, values.length - 1)).withValues(all).displayOnlyValue().create(x, y, w, 16, Component.literal(name), (b, v) -> change.accept(v));
    }

    // ---- searching ----
    private String query() { return Shop.source + "|" + Shop.kind + "|" + Shop.words + "|" + Shop.category + "|" + Shop.sort + "|" + Shop.page; }
    private void look(boolean force) {
        typed = -1;
        if (tab != 0 || !Shop.online()) return;
        if (!force && results != null && resultsFor.equals(query())) { fill(false); return; }
        // What is listed for another kind or source must not be picked as one of these.
        if (results != null && !resultsFor.startsWith(Shop.source + "|" + Shop.kind + "|")) { results = null; fill(true); }
        String q = query();
        JsonObject o = Shop.op("search");
        o.addProperty("source", Shop.source == 0 ? "modrinth" : "curated");
        o.addProperty("kind", Shop.KINDS[Shop.kind]);
        o.addProperty("text", Shop.words);
        o.addProperty("category", Shop.category);
        o.addProperty("sort", SORTS[Shop.sort]);
        o.addProperty("page", Shop.page);
        if (force) o.addProperty("refresh", true);
        int mine = ++request;
        loading = true;
        wrong = "";
        Shop.ask(o, a -> {
            if (mine != request) return;
            loading = false;
            results = a;
            resultsFor = q;
            List<String> c = new ArrayList<>();
            for (JsonElement e : Shop.list(a, "categories")) c.add(e.getAsString());
            boolean fresh = Shop.source == 1 && !c.equals(curatedCategories);
            if (fresh) curatedCategories = c;
            if (Minecraft.getInstance().gui.screen() != this) return;
            if (fresh) rebuildWidgets(); else fill(true);
        }, w -> { if (mine != request) return; loading = false; results = null; wrong = w; fill(true); });
    }

    // ---- lists ----
    private boolean free(JsonObject h) { return Shop.text(h, "status").isEmpty(); }
    private List<JsonObject> installed() {
        List<JsonObject> out = new ArrayList<>();
        if (Shop.online()) { for (JsonElement e : Shop.list(Shop.state, "installed")) if (Shop.text(e.getAsJsonObject(), "kind").equals(Shop.KINDS[Shop.kind])) out.add(e.getAsJsonObject()); }
        else if (Shop.kind == 0) out.addAll(Shop.loaded());
        String f = filter.toLowerCase(Locale.ROOT);
        out.removeIf(o -> !(Shop.text(o, "title") + " " + Shop.text(o, "file")).toLowerCase(Locale.ROOT).contains(f));
        return out;
    }
    private void selectVisible() {
        if (tab == 0) { for (JsonElement e : Shop.list(results, "hits")) { JsonObject h = e.getAsJsonObject(); if (free(h)) Shop.picks().put(Shop.key(h), h); } }
        else for (JsonObject o : installed()) if (Shop.text(o, "queued").isEmpty()) Shop.removals.add(Shop.text(o, "id"));
        fill(false);
    }
    private void act() {
        if (tab == 0) minecraft.gui.setScreen(ReviewScreen.install(this, new ArrayList<>(Shop.picks().values()), null));
        else minecraft.gui.setScreen(ReviewScreen.remove(this, new ArrayList<>(Shop.removals)));
    }

    /** Mods are built into the game while it starts. So it closes, the launcher puts the changes in place, and it comes back here. */
    private void restart() {
        int n = Shop.pendingCount();
        String back = Place.name();
        String what = "Minecraft closes" + (back.equals("your world") ? " and saves your world" : "") + ". " + (n == 1 ? "1 change is" : n + " changes are") + " put in place, and the game starts again" + (back.isEmpty() ? "" : ", straight back to " + back) + ". It takes as long as a normal start.";
        Minecraft.getInstance().gui.setScreen(new ConfirmScreen(yes -> {
            if (!yes) { Minecraft.getInstance().gui.setScreen(this); return; }
            JsonObject q = Place.here();
            q.addProperty("op", "restart");
            Shop.ask(q, a -> Minecraft.getInstance().stop(), w -> { Minecraft.getInstance().gui.setScreen(this); Shop.say(false, w); });
        }, Component.literal("Restart with your changes?"), Component.literal(what), Component.literal("Restart now"), Component.literal("Keep playing")));
    }

    private void fill(boolean top) {
        if (list == null) return;
        drawn = Shop.state;
        drawnOnline = Shop.online();
        List<Rows.Row> rows = new ArrayList<>();
        int columns = list.getWidth() >= 430 ? 2 : 1;
        if (tab == 0) {
            if (!Shop.online()) { if (Shop.asked) rows.add(Rows.words("Searching and downloading need the launcher. The Installed tab still shows the mods this game runs with.", Rows.SOFT, 0)); columns = 1; }
            else if (!wrong.isEmpty()) { rows.add(Rows.words(wrong, Rows.BAD, 0)); columns = 1; }
            else {
                String n = Shop.text(results, "note");
                JsonArray hits = Shop.list(results, "hits");
                if (hits.isEmpty()) { columns = 1; if (results != null) rows.add(Rows.words(n.isEmpty() ? "Nothing fits these words and this profile." : n, Rows.SOFT, 0)); }
                for (JsonElement e : hits) rows.add(hit(e.getAsJsonObject()));
            }
        } else if (tab == 1) {
            List<JsonObject> all = installed();
            Shop.removals.removeIf(id -> Shop.online() && idGone(id));
            for (JsonObject o : all) rows.add(item(o));
            if (all.isEmpty()) { columns = 1; rows.add(Rows.words(!Shop.online() && Shop.kind != 0 ? "Resource packs and shaders are listed when the launcher is open." : filter.isEmpty() ? "Nothing is installed here." : "Nothing matches the filter.", Rows.SOFT, 0)); }
        }
        if (tab != 2) list.set(rows, columns, top);
        if (side != null) side.set(waiting(), 1, false);
    }
    private boolean idGone(String id) { for (JsonElement e : Shop.list(Shop.state, "installed")) { JsonObject o = e.getAsJsonObject(); if (Shop.text(o, "id").equals(id)) return !Shop.text(o, "queued").isEmpty(); } return true; }

    static void panel(GuiGraphicsExtractor g, int x, int y, int right, int bottom) { g.fill(x, y, right, bottom, 0xC0161922); g.outline(x, y, right - x, bottom - y, 0xFF343947); }
    private static void card(GuiGraphicsExtractor g, int x, int y, int w, int h, boolean on, boolean over) { g.fill(x, y, x + w, y + h, over ? 0xC0262A36 : 0xB0161922); g.outline(x, y, w, h, on ? Rows.STAR : over ? 0xFF6C7284 : 0xFF343947); }
    private static void picture(GuiGraphicsExtractor g, Font f, int x, int y, String url, String title) {
        Identifier p = Shop.picture(url);
        if (p != null) { g.blit(RenderPipelines.GUI_TEXTURED, p, x, y, 0, 0, 28, 28, 28, 28); return; }
        g.fill(x, y, x + 28, y + 28, 0xFF2A3040);
        if (!title.isEmpty()) g.centeredText(f, title.substring(0, title.offsetByCodePoints(0, 1)).toUpperCase(Locale.ROOT), x + 14, y + 10, Rows.SKY);
    }
    static int write(GuiGraphicsExtractor g, Font f, String t, int x, int y, int color, int right) { if (t.isEmpty() || x + Math.min(18, f.width(t)) > right) return x; String s = Rows.fit(f, t, right - x); g.text(f, s, x, y, color); return x + f.width(s); }

    private Rows.Row hit(JsonObject h) {
        String key = Shop.key(h), title = Shop.text(h, "title"), status = Shop.text(h, "status");
        String state = switch (status) { case "installed" -> "Installed"; case "queued" -> Shop.source == 0 ? "Pending restart" : "Pending"; case "removing" -> "Will be removed"; default -> ""; };
        return new Rows.Row() {
            @Override int height(Font f, int w) { return 38; }
            @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) {
                boolean on = Shop.picks().containsKey(key);
                card(g, x, y, w, 38, on, over);
                picture(g, f, x + 5, y + 5, Shop.text(h, "icon"), title);
                int r = x + w - 18, tx = x + 38;
                int end = write(g, f, title, tx, y + 5, Rows.TEXT, r);
                String by = Shop.text(h, "author");
                if (!by.isEmpty()) write(g, f, "by " + by, end + 5, y + 5, Rows.DIM, r);
                if (state.isEmpty()) Rows.checkbox(g, x + w - 14, y + 4, on, over && mx >= x + w - 18 && my < y + 18);
                end = write(g, f, Shop.text(h, "source"), tx, y + 16, Shop.source == 0 ? Rows.GOOD : Rows.SKY, x + w - 4);
                if (!state.isEmpty()) end = write(g, f, state, end + 6, y + 16, Rows.STAR, x + w - 4);
                end = write(g, f, Shop.text(h, "fit").replace(" on Minecraft ", " "), end + 6, y + 16, Rows.SOFT, x + w - 4);
                if (Shop.number(h, "downloads") > 0) write(g, f, Shop.count(Shop.number(h, "downloads")) + " downloads", end + 6, y + 16, Rows.DIM, x + w - 4);
                write(g, f, Shop.text(h, "text"), tx, y + 27, Rows.SOFT, x + w - 4);
            }
            @Override void click(int x, int y, int w) { if (x >= w - 18 && y < 18) tick(); else activate(); }
            @Override void tick() { if (!free(h)) return; if (Shop.picks().remove(key) == null) Shop.picks().put(key, h); }
            @Override void activate() { if (Shop.text(h, "project").isEmpty()) Shop.say(false, title + " is not on Modrinth. Get it from its official source."); else minecraft.gui.setScreen(new DetailScreen(ModScreen.this, h)); }
            @Override String narration() { return title + ". " + Shop.text(h, "source") + ". " + state + (Shop.picks().containsKey(key) ? " Selected. " : ". ") + Shop.text(h, "text"); }
        };
    }
    private Rows.Row item(JsonObject o) {
        String id = Shop.text(o, "id"), title = Shop.text(o, "title"), queued = Shop.text(o, "queued");
        JsonArray clash = Shop.list(o, "conflicts");
        String about = !clash.isEmpty() ? clash.get(0).getAsString() : Shop.text(o, "note").isEmpty() ? Shop.text(o, "file") : Shop.text(o, "note");
        return new Rows.Row() {
            @Override int height(Font f, int w) { return 38; }
            @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) {
                boolean on = Shop.removals.contains(id);
                card(g, x, y, w, 38, on, over);
                int r = x + w - 18, tx = x + 6;
                int end = write(g, f, title, tx, y + 5, Rows.TEXT, r);
                write(g, f, Shop.text(o, "version"), end + 5, y + 5, Rows.DIM, r);
                if (!id.isEmpty() && queued.isEmpty()) Rows.checkbox(g, x + w - 14, y + 4, on, over && mx >= x + w - 18 && my < y + 18);
                if (id.isEmpty()) { write(g, f, "Running now", tx, y + 16, Rows.GOOD, x + w - 4); }
                else {
                    String fit = Shop.text(o, "fit");
                    end = tx - 6;
                    if (!queued.isEmpty()) end = write(g, f, queued.equals("remove") ? "Removed after restart" : queued.equals("replace") ? "Replaced after restart" : "On after restart", tx, y + 16, Rows.STAR, x + w - 4);
                    end = write(g, f, Shop.text(o, "source"), end + 6, y + 16, Rows.SKY, x + w - 4);
                    end = write(g, f, fit.equals("yes") ? "Fits this profile" : fit.equals("no") ? "May not fit" : "Fit not stated", end + 6, y + 16, fit.equals("yes") ? Rows.GOOD : fit.equals("no") ? Rows.BAD : Rows.SOFT, x + w - 4);
                    if (!Shop.flag(o, "enabled")) end = write(g, f, "Off", end + 6, y + 16, Rows.DIM, x + w - 4);
                }
                write(g, f, about, tx, y + 27, clash.isEmpty() ? Rows.DIM : Rows.BAD, x + w - 4);
            }
            @Override void click(int x, int y, int w) { if (x >= w - 18 && y < 18) tick(); else activate(); }
            @Override void tick() { if (id.isEmpty() || !queued.isEmpty()) return; if (!Shop.removals.remove(id)) Shop.removals.add(id); }
            @Override void activate() { if (Shop.text(o, "project").isEmpty()) tick(); else { JsonObject h = new JsonObject(); h.add("project", o.get("project")); h.add("title", o.get("title")); minecraft.gui.setScreen(new DetailScreen(ModScreen.this, h)); } }
            @Override String narration() { return title + " " + Shop.text(o, "version") + ". " + about + (Shop.removals.contains(id) ? ". Selected" : ""); }
        };
    }

    /** The queue, with a way to take back each change. */
    private List<Rows.Row> waiting() {
        List<Rows.Row> rows = new ArrayList<>();
        if (!Shop.online()) { if (Shop.asked) rows.add(Rows.words("Not available while the launcher is closed. Changes you queued before stay queued.", Rows.SOFT, 0)); return rows; }
        JsonObject q = Shop.object(Shop.state, "pending");
        String failed = Shop.text(q, "failed");
        if (!failed.isEmpty()) rows.add(Rows.words("The last attempt was undone: " + failed + ".", Rows.BAD, 0));
        for (JsonElement e : Shop.pending("add")) rows.add(change(e.getAsJsonObject(), "+ ", Rows.GOOD, Shop.text(e.getAsJsonObject(), "replaces").isEmpty() ? "" : "Replaces " + Shop.text(e.getAsJsonObject(), "replaces")));
        for (JsonElement e : Shop.pending("remove")) rows.add(change(e.getAsJsonObject(), "- ", Rows.BAD, ""));
        for (JsonElement e : Shop.pending("enable")) rows.add(change(e.getAsJsonObject(), "On: ", Rows.SKY, ""));
        if (rows.isEmpty()) rows.add(Rows.words("Nothing is waiting. Mods you choose are downloaded now. One button then restarts Minecraft with them and brings you back here.", Rows.DIM, 0));
        return rows;
    }
    private Rows.Row change(JsonObject o, String sign, int color, String extra) {
        boolean now = Shop.flag(o, "now");
        String about = now ? "Use now" : extra.isEmpty() ? "Pending restart" : extra;
        return new Rows.Row() {
            @Override int height(Font f, int w) { return 22; }
            @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) {
                if (over) g.fill(x, y, x + w, y + 22, 0x30FFFFFF);
                int end = write(g, f, sign, x + 2, y + 2, color, x + w - 14);
                end = write(g, f, Shop.text(o, "title"), end, y + 2, Rows.TEXT, x + w - 14);
                write(g, f, Shop.text(o, "version"), end + 4, y + 2, Rows.DIM, x + w - 14);
                boolean use = over && now && my >= y + 11 && mx < x + w - 14;
                write(g, f, about, x + 2, y + 12, now ? use ? Rows.TEXT : Rows.SKY : Rows.DIM, x + w - 14);
                g.text(f, "x", x + w - 9, y + 2, over && mx >= x + w - 14 ? Rows.TEXT : Rows.DIM);
            }
            private int draw2(GuiGraphicsExtractor g, Font f, String t, int x, int y, int c, int r) { return ModScreen.write(g, f, t, x, y, c, r); }
            @Override void click(int x, int y, int w) { if (x >= w - 14) cancel(); else if (now && y >= 11) Shop.applyNow(o); }
            private void cancel() {
                JsonObject q = Shop.op("cancel");
                JsonArray ids = new JsonArray();
                ids.add(Shop.text(o, "id"));
                q.add("ids", ids);
                Shop.ask(q, a -> { List<String> n = new ArrayList<>(); for (JsonElement e : Shop.list(a, "cancelled")) n.add(e.getAsString()); Shop.say(true, "Cancelled: " + String.join(", ", n)); Shop.refresh(); });
            }
            @Override void activate() { if (now) Shop.applyNow(o); }
            @Override void tick() { cancel(); }
            @Override String narration() { return sign + Shop.text(o, "title") + ", " + about + ". Space cancels it" + (now ? ", enter uses it now." : "."); }
        };
    }

    // ---- drawing ----
    @Override public void tick() {
        Shop.tick();
        if (typed > 0 && --typed == 0) look(false);
        if (Shop.state != drawn) {
            boolean back = Shop.online() && !drawnOnline;
            // The same list with new labels, so it keeps its place.
            if (drawn != null && Shop.online() && tab == 0 && results != null && !(Shop.object(Shop.state, "pending").equals(Shop.object(drawn, "pending")) && Shop.list(Shop.state, "installed").equals(Shop.list(drawn, "installed")))) relabel();
            fill(false);
            if (back) look(false);
        }
        int n = tab == 0 ? Shop.picks().size() : Shop.removals.size();
        boolean on = Shop.online(), offered = on && !Shop.busy() && Shop.pendingCount() > 0;
        if (act != null) { act.active = on && n > 0 && !(tab == 0 && Shop.busy()); act.setMessage(Component.literal(tab == 0 ? "Review download (" + n + ")" : "Review removal (" + n + ")")); }
        if (tab != 2) { visible.active = on; clear.active = n > 0; }
        if (after != null && tab == 0) { long pages = Shop.number(results, "pages"); after.active = on && !loading && Shop.page + 1 < pages; before.active = on && !loading && Shop.page > 0; }
        if (wide || tab == 2) { stop.visible = Shop.busy(); cancelAll.visible = !stop.visible; cancelAll.active = on && Shop.pendingCount() > 0; restart.visible = offered; }
    }
    /** Update the labels of the shown results after the queue changed. */
    private void relabel() {
        for (JsonElement e : Shop.list(results, "hits")) {
            JsonObject h = e.getAsJsonObject();
            String id = Shop.text(h, "project"), s = "";
            for (JsonElement i : Shop.list(Shop.state, "installed")) if (!id.isEmpty() && Shop.text(i.getAsJsonObject(), "project").equals(id)) s = Shop.text(i.getAsJsonObject(), "queued").equals("remove") ? "removing" : "installed";
            for (JsonElement i : Shop.pending("add")) if (!id.isEmpty() && Shop.text(i.getAsJsonObject(), "project").equals(id)) s = "queued";
            h.addProperty("status", s);
        }
    }

    @Override public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        if (wide) panel(g, sideX, 46, width - 8, height - 4);
        else if (tab == 2) panel(g, 4, 23, width - 4, height - 28);
        super.extractRenderState(g, mouseX, mouseY, delta);
        JsonObject p = Shop.object(Shop.state, "profile");
        int limit = width - 8 - 44 - 6 - (wide ? 120 : 170);
        int end = write(g, font, "Mods", 8, 9, Rows.TEXT, limit);
        if (p != null) write(g, font, Shop.text(p, "name") + ", " + Shop.text(p, "loader") + ", " + Shop.text(p, "game"), end + 8, 9, Rows.DIM, limit);
        else if (Shop.asked) write(g, font, "Launcher closed, view only", end + 8, 9, Rows.STAR, limit);
        if (wide) {
            int n = Shop.pendingCount();
            write(g, font, n == 0 ? "Pending changes" : "Pending changes (" + n + ")", sideX + 6, 51, n == 0 ? Rows.SOFT : Rows.STAR, width - 12);
            write(g, font, n == 0 ? "" : "Mods load after a restart", sideX + 6, 61, Rows.DIM, width - 12);
            progress(g, sideX + 6, height - 66, width - 14);
        } else if (tab == 2) progress(g, 8, height - 22, width - 126);
        // Messages, or what the list shows.
        int right = tab == 2 ? (Shop.pendingCount() > 0 ? restart : cancelAll).getX() - 4 : act == null ? width - 126 : tab == 0 ? before.getX() - 4 : act.getX() - 4;
        if (tab == 2 && Shop.busy()) return;
        String note = Shop.note();
        if (!note.isEmpty()) {
            List<net.minecraft.util.FormattedCharSequence> l = font.split(Component.literal(note), Math.max(40, right - 8));
            if (l.size() > 2) { int h = l.size() * 10 + 6, w = list.getWidth(); l = font.split(Component.literal(note), w - 10); h = l.size() * 10 + 6; int y = height - 28 - h; g.nextStratum(); g.fill(8, y, 8 + w, y + h, 0xF0161922); g.outline(8, y, w, h, Shop.noteGood ? Rows.GOOD : Rows.BAD); for (var s : l) { g.text(font, s, 13, y + 4, Rows.TEXT); y += 10; } }
            else { int y = l.size() == 1 ? height - 18 : height - 23; for (var s : l) { g.text(font, s, 8, y, Shop.noteGood ? Rows.GOOD : Rows.BAD); y += 10; } }
        } else if (loading) write(g, font, "Searching", 8, height - 18, Rows.SOFT, right);
        else if (tab == 0 && results != null && Shop.online()) { String n = Shop.text(results, "note"); write(g, font, n.isEmpty() ? Shop.number(results, "total") + " found" : n, 8, height - 18, Rows.DIM, right); }
        else if (tab == 1) write(g, font, installed().size() + (Shop.online() ? " installed" : " running"), 8, height - 18, Rows.DIM, right);
        if (tab == 0 && before != null && Shop.number(results, "pages") > 0) g.centeredText(font, (Shop.page + 1) + "/" + Shop.number(results, "pages"), (before.getX() + 16 + after.getX()) / 2, height - 18, Rows.SOFT);
    }
    /** How far the download is, in files and bytes. */
    private void progress(GuiGraphicsExtractor g, int x, int y, int right) {
        JsonObject j = Shop.object(Shop.state, "job");
        if (j == null || !Shop.text(j, "status").equals("running")) return;
        long done = Shop.number(j, "done"), total = Shop.number(j, "total");
        JsonArray parts = Shop.list(j, "parts");
        int ready = 0;
        for (JsonElement e : parts) { String s = Shop.text(e.getAsJsonObject(), "state"); if (s.equals("checked") || s.equals("queued")) ready++; }
        write(g, font, Shop.text(j, "stage"), x, y, Rows.TEXT, right);
        write(g, font, ready + " of " + parts.size() + " files" + (total > 0 ? ", " + Shop.size(done) + " of " + Shop.size(total) : ""), x, y + 10, Rows.SOFT, right);
        g.fill(x, y + 21, right, y + 25, 0xFF2A3040);
        double f = j.has("fraction") && j.get("fraction").isJsonPrimitive() ? Math.min(1, j.get("fraction").getAsDouble()) : 0;
        g.fill(x, y + 21, x + (int) ((right - x) * f), y + 25, Rows.STAR);
    }

    @Override protected void setInitialFocus() { if (search != null) setInitialFocus(search); }
    @Override public void onClose() { minecraft.gui.setScreen(parent); }
    @Override public boolean isPauseScreen() { return parent == null || parent.isPauseScreen(); }
}
