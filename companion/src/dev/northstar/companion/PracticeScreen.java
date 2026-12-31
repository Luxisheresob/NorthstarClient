package dev.northstar.companion;

import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.ConfirmScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** The player's own times, measured up: key figures, how they develop, how far they spread, and every try. */
public final class PracticeScreen extends Screen implements Night.Look {
    private static final int WIDTH = 620, SHOWN = 50, FIGURES = 70, PANELS = 118;
    private static final int PANEL = 0xFF10162B, LINE = 0xFF27304D, GRID = 0xFF1D2540, POINT = 0xFF6C8FF0, TREND = 0xFFDCE5FF;
    private static final DateTimeFormatter TODAY = DateTimeFormatter.ofPattern("HH:mm:ss", Locale.ROOT), EARLIER = DateTimeFormatter.ofPattern("d MMM HH:mm", Locale.ENGLISH);
    /** The move that is open, and the one that was open last in each style. */
    private static Practice.Move move = Practice.Move.CRIT;
    private static final Map<Practice.Style, Practice.Move> LAST = new java.util.EnumMap<>(Practice.Style.class);
    /** In a small window: the table instead of the graphs. */
    private static boolean table;

    private final Screen parent;
    private Rows list;
    private Button openStyle, open;
    private int left, wide, seen = -1, panels;
    private boolean none;
    private Sum sum = new Sum(List.of(), Practice.Move.CRIT);

    public PracticeScreen(Screen parent) { super(Component.literal("Practice")); this.parent = parent; if (Practice.latest != null) show(Practice.latest); Practice.latest = null; }
    private static void show(Practice.Move m) { move = m; LAST.put(m.style, m); }

    /** The button in the pause menu, left of the Mods button if that is there. */
    public static Button opener(Screen from) {
        return Button.builder(Component.literal("Practice"), b -> Minecraft.getInstance().gui.setScreen(new PracticeScreen(from))).bounds(from.width - 66 - (ModScreen.offered() ? 64 : 0), 6, 60, 20).tooltip(Tooltip.create(Component.literal("NorthstarClient: your times for crits, combos, crystals, carts and more"))).build();
    }

    // ---- what the numbers say ----
    /** Everything that is worked out from the tries of one move. */
    private static final class Sum {
        final List<Practice.Try> all, good = new ArrayList<>();
        final int average, median, spread, worked, of;
        final String trend, misses;
        Sum(List<Practice.Try> all, Practice.Move m) {
            this.all = all;
            for (Practice.Try t : all) if (t.ok) good.add(t);
            int n = good.size();
            average = mean(n - 10, n);
            List<Practice.Try> late = good.subList(Math.max(0, n - SHOWN), n);
            int[] v = late.stream().mapToInt(t -> t.ms).sorted().toArray();
            median = v.length == 0 ? -1 : (v[(v.length - 1) / 2] + v[v.length / 2]) / 2;
            double mid = 0, off = 0;
            for (int x : v) mid += x / (double) v.length;
            for (int x : v) off += (x - mid) * (x - mid);
            spread = v.length < 3 ? -1 : (int) Math.round(Math.sqrt(off / (v.length - 1)));
            of = Math.min(SHOWN, all.size());
            Map<String, Integer> why = new HashMap<>();
            int ok = 0;
            for (Practice.Try t : all.subList(all.size() - of, all.size())) if (t.ok) ok++; else if (!t.waits) why.merge(reason(t.note), 1, Integer::sum);
            worked = ok;
            int k = Math.min(10, n / 2);
            if (k < 5) trend = "A trend needs 10 that worked. So far: " + n;
            else {
                int d = mean(n - k, n) - mean(n - 2 * k, n - k);
                trend = "Last " + k + ": " + (d == 0 ? "the same as" : m.amount(Math.abs(d)) + (m.hits() ? d > 0 ? " more than" : " fewer than" : d < 0 ? " faster than" : " slower than")) + " the " + k + " before";
            }
            String most = null;
            int missed = 0;
            for (var e : why.entrySet()) { missed += e.getValue(); if (most == null || e.getValue() > why.get(most)) most = e.getKey(); }
            misses = most == null ? "" : "Most misses: " + most + " (" + why.get(most) + " of " + missed + ")";
        }
        int mean(int from, int to) { long s = 0; from = Math.max(0, from); for (int i = from; i < to; i++) s += good.get(i).ms; return to <= from ? -1 : (int) Math.round(s / (double) (to - from)); }
        /** Misses of the same kind have different numbers in their notes. */
        private static String reason(String s) {
            return s.startsWith("Weapon ") ? "weapon not ready" : s.startsWith("Drawn for") ? "not fully drawn" : s.startsWith("Fell only") ? "too low" : s.endsWith("No explosion") ? "no explosion"
                : s.endsWith("no health back") ? "no health back" : s.endsWith("missed the water") ? "missed the water" : s.startsWith("Not in your hand") ? "too slow" : s.toLowerCase(Locale.ROOT);
        }
    }

    // ---- what can be pressed ----
    private boolean tall() { return height >= 330; }
    private boolean graphs() { return !none && (tall() || !table); }
    @Override protected void init() {
        wide = Math.min(WIDTH, width - 16);
        left = (width - wide) / 2;
        none = Practice.tries(move).isEmpty();
        addRenderableWidget(button("Done", left + wide - 40, 6, 40, this::onClose));
        openStyle = tabs(28, List.of(Practice.Style.values()), s -> s.title, move.style, s -> show(LAST.getOrDefault(s, s.moves().get(0))));
        open = tabs(48, move.style.moves(), m -> m.title, move, PracticeScreen::show);
        int foot = height - 29, room = foot - PANELS;
        panels = !graphs() ? 0 : tall() ? Math.max(93, Math.min(200, room / 2)) : room;
        list = new Rows(left, 0, wide, 20, "Tries");
        if (none || tall() || table) {
            int y = PANELS + (panels == 0 ? 0 : panels + 6) + (none ? 0 : 13);
            list = addRenderableWidget(new Rows(left, y, wide, foot - y, "Tries"));
        }
        addRenderableWidget(Button.builder(where(), b -> { Practice.next(); b.setMessage(where()); }).bounds(left, height - 23, 130, 17).tooltip(Tooltip.create(Component.literal("Where your last times show up while you play"))).build());
        addRenderableWidget(button("Clear", left + 134, height - 23, 44, this::clear)).active = !none;
        if (!none && !tall()) addRenderableWidget(button(table ? "Show graphs" : "Show all tries", left + wide - 90, height - 23, 90, () -> { table = !table; rebuildWidgets(); }));
        fill(true);
    }
    /** A line of buttons, one of which is open. In a narrow window they share the line. */
    private <T> Button tabs(int y, List<T> all, java.util.function.Function<T, String> name, T now, java.util.function.Consumer<T> pick) {
        int room = -3, x = left;
        for (T t : all) room += font.width(name.apply(t)) + 17;
        Button found = null;
        for (T t : all) {
            int w = room <= wide ? font.width(name.apply(t)) + 14 : (wide - 3 * (all.size() - 1)) / all.size();
            Button b = addRenderableWidget(button(name.apply(t), x, y, w, () -> { pick.accept(t); rebuildWidgets(); }));
            if (t == now) { b.active = false; found = b; }
            x += w + 3;
        }
        return found;
    }
    private void mark(GuiGraphicsExtractor g, Button b, String name) {
        Night.box(g, b.getX(), b.getY(), b.getWidth(), b.getHeight(), 0xFF2B2A3F, Rows.STAR);
        g.centeredText(font, Rows.fit(font, name, b.getWidth() - 4), b.getX() + b.getWidth() / 2, b.getY() + 5, Rows.STAR);
    }
    private Button button(String t, int x, int y, int w, Runnable r) { return Button.builder(Component.literal(t), b -> r.run()).bounds(x, y, w, 17).build(); }
    private static Component where() { return Component.literal("While playing: " + Practice.PLACES[Practice.place]); }
    private void clear() {
        Practice.Move m = move;
        Minecraft.getInstance().gui.setScreen(new ConfirmScreen(yes -> { if (yes) Practice.clear(m); Minecraft.getInstance().gui.setScreen(this); }, Component.literal("Clear these times?"), Component.literal("All tries and the best one for " + m.title + " are deleted. This can't be undone."), Component.literal("Delete"), Component.literal("Cancel")));
    }

    // ---- the table ----
    private static String clock(long at) { ZonedDateTime t = Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault()); return t.format(t.toLocalDate().equals(LocalDate.now()) ? TODAY : EARLIER); }
    private void fill(boolean top) {
        seen = Practice.version;
        sum = new Sum(new ArrayList<>(Practice.tries(move)), move);
        List<Rows.Row> rows = new ArrayList<>();
        for (int i = sum.all.size() - 1; i >= 0 && rows.size() < 100; i--) rows.add(entry(sum.all.get(i), i + 1, sum.average));
        rows.add(Rows.words(move.how, Rows.SOFT, 0));
        rows.add(Rows.words("This only times what you do yourself. It never plays for you.", Rows.DIM, 0));
        list.set(rows, 1, top);
    }
    private static final int NUMBER = 6, TIME = 36, AGAINST = 98, DETAILS = 170;
    private Rows.Row entry(Practice.Try t, int number, int average) {
        return new Rows.Row() {
            @Override int height(Font f, int w) { return 11; }
            @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) {
                g.fill(x, y - 1, x + w, y + 13, over ? 0xFF1F2A4A : number % 2 == 0 ? 0xFF10162B : 0xFF0C1122);
                String when = clock(t.at);
                int right = x + w - 6 - f.width(when);
                g.text(f, "" + number, x + NUMBER, y + 2, Rows.DIM, false);
                g.text(f, t.value(), x + TIME, y + 2, t.ok ? t.ms == Practice.best(t.move) ? Rows.STAR : Rows.TEXT : Rows.BAD, false);
                if (t.ok) { int d = t.ms - average; g.text(f, (d > 0 ? "+" : "") + d, x + AGAINST, y + 2, d == 0 ? Rows.DIM : d < 0 != t.move.hits() ? Rows.GOOD : 0xFFE9B08A, false); }
                g.text(f, Rows.fit(f, t.note, right - 8 - x - DETAILS), x + DETAILS, y + 2, Rows.SOFT, false);
                g.text(f, when, right, y + 2, Rows.DIM, false);
            }
            @Override String narration() { return "Try " + number + ": " + t.value() + ". " + t.note + ". " + clock(t.at); }
        };
    }

    // ---- drawing ----
    @Override public void tick() { if (seen == Practice.version) return; if (none != Practice.tries(move).isEmpty()) rebuildWidgets(); else fill(false); }
    @Override public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        g.fill(0, 0, width, height, 0xF6090D1A);
        super.extractRenderState(g, mouseX, mouseY, delta);
        Night.star(g, left + 6, 14);
        g.text(font, "Practice", left + 17, 11, Rows.TEXT, false);
        g.text(font, move.title + ", " + sum.all.size() + (sum.all.size() == 1 ? " try" : " tries"), left + 24 + font.width("Practice"), 11, Rows.DIM, false);
        mark(g, openStyle, move.style.title);
        mark(g, open, move.title);
        figures(g);
        if (graphs()) {
            int side = Math.max(120, wide * 32 / 100);
            course(g, left, PANELS, wide - side - 5, panels, mouseX, mouseY);
            spread(g, left + wide - side, PANELS, side, panels, mouseX, mouseY);
        }
        if (!none && (tall() || table)) {
            int y = list.getY() - 11;
            String[] names = {"No.", move.hits() ? "Hits" : "Time", "To average", "Details"};
            int[] at = {NUMBER, TIME, AGAINST, DETAILS};
            for (int i = 0; i < 4; i++) g.text(font, names[i], left + at[i], y, Rows.DIM, false);
            g.text(font, "When", left + wide - 11 - font.width("When"), y, Rows.DIM, false);
        }
    }
    private void figures(GuiGraphicsExtractor g) {
        Practice.Try last = none ? null : sum.all.get(sum.all.size() - 1);
        int best = Practice.best(move);
        String[] names = {"Last", "Best", "Average", "Median", "Spread", "Worked"};
        String[] values = {last == null ? "-" : last.value(), amount(best), amount(sum.average), amount(sum.median), sum.spread < 0 ? "-" : "±" + sum.spread + (move.hits() ? "" : " ms"), sum.of == 0 ? "-" : Math.round(sum.worked * 100f / sum.of) + "%"};
        Night.box(g, left, FIGURES, wide, 28, PANEL, LINE);
        for (int i = 0; i < 6; i++) {
            int x = left + wide * i / 6;
            if (i > 0) g.fill(x, FIGURES + 5, x + 1, FIGURES + 23, LINE);
            g.text(font, names[i], x + 7, FIGURES + 5, Rows.DIM, false);
            g.text(font, values[i], x + 7, FIGURES + 16, values[i].equals("-") ? Rows.DIM : i == 0 && !last.ok && !last.waits ? Rows.BAD : i == 1 ? Rows.STAR : Rows.TEXT, false);
        }
        if (none) return;
        boolean both = font.width(sum.trend) + font.width(sum.misses) + 20 <= wide;
        g.text(font, Rows.fit(font, both || !table || sum.misses.isEmpty() ? sum.trend : sum.misses, wide), left + 1, FIGURES + 34, Rows.SOFT, false);
        if (both) g.text(font, sum.misses, left + wide - 1 - font.width(sum.misses), FIGURES + 34, Rows.SOFT, false);
    }
    private static String amount(int n) { return n < 0 ? "-" : move.amount(n); }

    /** The highest time a graph has room for. A single very slow try is drawn at the edge, so that it doesn't press the rest together. */
    private static int most(List<Practice.Try> of) {
        int[] v = of.stream().mapToInt(t -> t.ms).filter(x -> x >= 0).sorted().toArray();
        return v.length == 0 ? 1 : Math.max(1, Math.min(v[v.length - 1], v[(v.length - 1) * 9 / 10] * 3 / 2));
    }
    /** A round number at or above this one: 1, 2 or 5 with zeros. */
    private static int round(double v) { double p = Math.pow(10, Math.floor(Math.log10(Math.max(1, v)))), f = v / p; return (int) Math.max(1, Math.round((f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * p)); }
    /** From here on in the monitor's own pixels, which are finer than Minecraft's. */
    private int fine(GuiGraphicsExtractor g) { int s = Math.max(1, minecraft.getWindow().getGuiScale()); g.pose().pushMatrix(); g.pose().scale(1f / s, 1f / s); return s; }
    private static void line(GuiGraphicsExtractor g, int x0, int y0, int x1, int y1, int thick, int color) {
        for (int x = x0; x < x1; x++) {
            int a = y0 + (int) Math.round((y1 - y0) * (x - x0) / (double) (x1 - x0)), b = y0 + (int) Math.round((y1 - y0) * (x + 1 - x0) / (double) (x1 - x0));
            g.fill(x, Math.min(a, b) - thick / 2, x + 1, Math.max(a, b) - thick / 2 + thick, color);
        }
    }
    private static void dot(GuiGraphicsExtractor g, int x, int y, int r, int color) { for (int d = -r; d <= r; d++) { int h = (int) Math.round(Math.sqrt((r + 0.4) * (r + 0.4) - d * d)); g.fill(x - h, y + d, x + h + 1, y + d + 1, color); } }
    private static void cross(GuiGraphicsExtractor g, int x, int y, int r, int thick, int color) { for (int d = -r; d <= r; d++) { g.fill(x + d, y + d, x + d + thick, y + d + 1, color); g.fill(x + d, y - d, x + d + thick, y - d + 1, color); } }
    private static void dashes(GuiGraphicsExtractor g, int x0, int x1, int y, int size, int thick, int color) { for (int x = x0; x < x1; x += size * 2) g.fill(x, y, Math.min(x1, x + size), y + thick, color); }

    /** Every try in its order, with the average of the last five that worked. */
    private void course(GuiGraphicsExtractor g, int x, int y, int w, int h, int mouseX, int mouseY) {
        Night.box(g, x, y, w, h, PANEL, LINE);
        List<Practice.Try> shown = sum.all.subList(Math.max(0, sum.all.size() - SHOWN), sum.all.size());
        int lo = Integer.MAX_VALUE, hi = most(shown), first = sum.all.size() - shown.size() + 1, best = Practice.best(move);
        for (Practice.Try t : shown) if (t.ms >= 0) lo = Math.min(lo, t.ms);
        lo = Math.min(lo, hi);
        // From zero, unless all of them are far from it and close together.
        boolean near = lo > hi * 0.6 && !move.hits();
        int lines = h > 130 ? 5 : 3, step = near ? round((hi - lo) * 1.3 / lines) : round(hi / (double) lines), base = near ? Math.max(0, (lo / step - 1) * step) : 0, top = base + Math.max(1, (int) Math.ceil((hi - base) / (double) step)) * step;
        int ax = x + 10 + Math.max(font.width("" + top), font.width("" + base)), right = x + w - 8, up = y + 25, foot = y + h - 16;
        for (int v = base; v <= top; v += step) { int at = foot - (int) ((long) (foot - up) * (v - base) / (top - base)); g.text(font, "" + v, ax - 4 - font.width("" + v), at - 4, Rows.DIM, false); }
        g.text(font, "No. " + first, ax, foot + 5, Rows.DIM, false);
        String end = "No. " + sum.all.size();
        // Under the last point, which is not at the edge while there are few.
        int under = ax + (2 * shown.size() - 1) * (right - ax) / (2 * Math.max(12, shown.size())) - font.width(end) / 2;
        if (shown.size() > 1) g.text(font, end, Math.min(right - font.width(end), Math.max(ax + font.width("No. " + first) + 8, under)), foot + 5, Rows.DIM, false);

        int s = fine(g), X0 = ax * s, X1 = right * s, Y0 = up * s, Y1 = foot * s, n = shown.size(), thin = Math.max(1, (s + 1) / 2), r = Math.max(1, Math.round(s * 1.3f)), c = Math.max(2, Math.round(s * 1.5f));
        for (int v = base; v <= top; v += step) { int at = Y1 - (int) ((long) (Y1 - Y0) * (v - base) / (top - base)); g.fill(X0, at, X1, at + 1, v == base ? 0xFF46527A : GRID); }
        if (best >= base && best <= top) dashes(g, X0, X1, Y1 - (int) ((long) (Y1 - Y0) * (best - base) / (top - base)), 3 * s, thin, 0xB0FFD27A);
        int over = -1, slots = Math.max(12, n);
        if (mouseX >= ax && mouseX < right && mouseY >= y && mouseY < y + h) { over = (int) ((long) (mouseX - ax) * slots / (right - ax)); if (over >= n) over = -1; }
        if (over >= 0) { int at = X0 + (int) ((2L * over + 1) * (X1 - X0) / (2L * slots)); g.fill(at, Y0, at + 1, Y1, 0xFF7283B8); }
        // The points first, then the line on top of them.
        int[] px = new int[n], ay = new int[n];
        int k = sum.good.size();
        for (Practice.Try t : shown) if (t.ok) k--;
        for (int i = 0; i < n; i++) {
            Practice.Try t = shown.get(i);
            px[i] = X0 + (int) ((2L * i + 1) * (X1 - X0) / (2L * slots));
            int at = t.ms < 0 ? Y1 : Y1 - (int) ((long) (Y1 - Y0) * (Math.min(t.ms, top) - base) / (top - base));
            boolean out = t.ms > top;
            ay[i] = -1;
            if (t.ok) { k++; ay[i] = Y1 - (int) ((long) (Y1 - Y0) * (Math.max(base, Math.min(top, sum.mean(k - 5, k))) - base) / (top - base)); dot(g, px[i], at, i == over ? r + s / 2 + 1 : r, t.ms == best ? Rows.STAR : i == over ? Rows.TEXT : POINT); }
            else cross(g, px[i], at, c + (i == over ? 1 : 0), thin, t.waits ? Rows.DIM : Rows.BAD);
            // An arrow up: higher than the graph.
            if (out) for (int d = 0; d <= c; d++) g.fill(px[i] - d, at - r - 2 - 2 * c + d, px[i] + d + 1, at - r - 1 - 2 * c + d, t.ok ? POINT : Rows.BAD);
        }
        for (int i = 0, before = -1; i < n; i++) if (ay[i] >= 0) { if (before >= 0) line(g, px[before], ay[before], px[i], ay[i], thin + (s > 2 ? 1 : 0), TREND); before = i; }
        g.pose().popMatrix();

        if (over >= 0) { Practice.Try t = shown.get(over); g.text(font, Rows.fit(font, "No. " + (first + over) + ": " + t.value() + ", " + t.note, w - 14), x + 7, y + 7, Rows.TEXT, false); return; }
        // What the marks mean, as far as there is room.
        int at = x + 7;
        String[] names = {move.hits() ? "Hits in a row" : "Milliseconds", "Worked", "Missed", "Average of 5", "Best"};
        int[] colors = {0, POINT, Rows.BAD, TREND, Rows.STAR};
        for (int i = 0; i < names.length && at + font.width(names[i]) + 9 < x + w - 4; i++) {
            if (i > 0) {
                fine(g);
                int cx = (at + 3) * s, cy = (y + 11) * s;
                if (i == 1) dot(g, cx, cy, r, colors[i]); else if (i == 2) cross(g, cx, cy, c, thin, colors[i]); else if (i == 3) g.fill(cx - 3 * s, cy, cx + 3 * s, cy + thin + 1, colors[i]); else dashes(g, cx - 3 * s, cx + 3 * s, cy, 2 * s, thin, colors[i]);
                g.pose().popMatrix();
                at += 9;
            }
            g.text(font, names[i], at, y + 7, i == 0 ? Rows.SOFT : Rows.DIM, false);
            at += font.width(names[i]) + 8;
        }
    }
    /** How often each time came up among those that worked. */
    private void spread(GuiGraphicsExtractor g, int x, int y, int w, int h, int mouseX, int mouseY) {
        Night.box(g, x, y, w, h, PANEL, LINE);
        List<Practice.Try> late = sum.good.subList(Math.max(0, sum.good.size() - SHOWN), sum.good.size());
        if (late.size() < 3) { g.text(font, "How often", x + 7, y + 7, Rows.SOFT, false); g.text(font, Rows.fit(font, "From 3 that worked", w - 14), x + 7, y + 22, Rows.DIM, false); return; }
        int lo = Integer.MAX_VALUE, hi = most(late), max = 0;
        for (Practice.Try t : late) { lo = Math.min(lo, t.ms); max = Math.max(max, t.ms); }
        int step = round((hi - lo) / 7.0), from = lo / step * step, n = Math.max(3, (hi - from) / step + 1), most = 1, over = -1;
        int[] count = new int[n];
        for (Practice.Try t : late) most = Math.max(most, ++count[Math.min(n - 1, (t.ms - from) / step)]);
        boolean more = max >= from + n * step;
        int x0 = x + 8, x1 = x + w - 8, up = y + 22, foot = y + h - 16;
        if (mouseX >= x0 && mouseX < x1 && mouseY >= y && mouseY < y + h) over = Math.min(n - 1, (mouseX - x0) * n / (x1 - x0));
        g.text(font, "" + from, x0, foot + 5, Rows.DIM, false);
        String end = more ? (from + (n - 1) * step) + "+" + (move.hits() ? " hits" : " ms") : amount(from + n * step);
        g.text(font, end, x1 - font.width(end), foot + 5, Rows.DIM, false);
        int s = fine(g), X0 = x0 * s, X1 = x1 * s, Y0 = up * s, Y1 = foot * s, gap = Math.max(1, s / 2);
        for (int i = 0; i < n; i++) {
            int a = X0 + (X1 - X0) * i / n + gap, b = X0 + (X1 - X0) * (i + 1) / n - gap, high = (Y1 - Y0) * count[i] / most;
            if (high > 0) g.fill(a, Y1 - high, b, Y1, i == over ? TREND : POINT);
        }
        g.fill(X0, Y1, X1, Y1 + 1, 0xFF46527A);
        int mid = X0 + (int) ((long) (X1 - X0) * (sum.median - from) / ((long) n * step) + (X1 - X0) / (2L * n * step));
        for (int at = Y0 - 3 * s; at < Y1; at += 4 * s) g.fill(mid, at, mid + gap, Math.min(Y1, at + 2 * s), Rows.TEXT);
        g.pose().popMatrix();
        String say = over < 0 ? "How often, median " + sum.median : (more && over == n - 1 ? from + over * step + " and more" : step == 1 ? "" + (from + over) : from + over * step + " to " + (from + (over + 1) * step - 1)) + (move.hits() ? " hits: " : " ms: ") + count[over] + "x";
        if (over < 0 && font.width(say) > w - 14) say = "How often";
        g.text(font, Rows.fit(font, say, w - 14), x + 7, y + 7, over < 0 ? Rows.SOFT : Rows.TEXT, false);
    }

    @Override public void onClose() { minecraft.gui.setScreen(parent); }
    /** Only a world on this computer can stop meanwhile. */
    @Override public boolean isPauseScreen() { return true; }
}