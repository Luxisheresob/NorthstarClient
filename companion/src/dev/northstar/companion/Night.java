package dev.northstar.companion;

import java.util.Locale;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;

/** The look of NorthstarClient's own screens: flat and calm, in the launcher's colours. */
final class Night {
    /** Skies for pictures that are missing: above, below. The same seven moods as in the launcher. */
    private static final int[][] MOODS = {{0xFF101A45, 0xFF4F7CC8}, {0xFF1C1547, 0xFF9C5CB4}, {0xFF0C2342, 0xFF35A09A}, {0xFF261A4C, 0xFFD0787A}, {0xFF14224F, 0xFFC79A66}, {0xFF0E1F3F, 0xFF559FC8}, {0xFF17173F, 0xFF6A70D4}};
    private static final int INK = 0xFF22180A, CARD = 0xFF172042, CARD_OVER = 0xFF1F2B57, EDGE = 0xFF33406E;

    private Night() { }

    /** Marks these screens, so that Minecraft's buttons on them are drawn flat as well. */
    interface Look { }

    static void sky(GuiGraphicsExtractor g, int w, int h) { g.fillGradient(0, 0, w, h, 0xF4101733, 0xF4090D1D); }
    /** A filled box whose corners are cut by one pixel. */
    static void box(GuiGraphicsExtractor g, int x, int y, int w, int h, int fill, int line) {
        g.fill(x + 1, y + 1, x + w - 1, y + h - 1, fill);
        g.fill(x + 1, y, x + w - 1, y + 1, line);
        g.fill(x + 1, y + h - 1, x + w - 1, y + h, line);
        g.fill(x, y + 1, x + 1, y + h - 1, line);
        g.fill(x + w - 1, y + 1, x + w, y + h - 1, line);
    }
    static void card(GuiGraphicsExtractor g, int x, int y, int w, int h, boolean on, boolean over) { int c = over ? CARD_OVER : CARD; box(g, x, y, w, h, c, on ? Rows.STAR : c); }
    /** One of Minecraft's own buttons or text fields on these screens. */
    static boolean widget(GuiGraphicsExtractor g, String name, int x, int y, int w, int h) {
        switch (name) {
            case "widget/button" -> box(g, x, y, w, h, CARD, EDGE);
            case "widget/button_highlighted" -> box(g, x, y, w, h, CARD_OVER, Rows.STAR);
            case "widget/button_disabled" -> box(g, x, y, w, h, 0xFF111831, 0xFF1E2747);
            case "widget/text_field" -> box(g, x, y, w, h, 0xFF0B1024, EDGE);
            case "widget/text_field_highlighted" -> box(g, x, y, w, h, 0xFF0B1024, Rows.STAR);
            default -> { return false; }
        }
        return true;
    }
    /** A button inside a list. Golden for what adds something, quiet for the rest. */
    static void button(GuiGraphicsExtractor g, Font f, String t, int x, int y, int w, int h, boolean golden, boolean over) {
        if (golden) box(g, x, y, w, h, over ? 0xFFFFE3A6 : Rows.STAR, over ? 0xFFFFE3A6 : Rows.STAR); else box(g, x, y, w, h, over ? 0xFF2C3A70 : 0xFF222D59, over ? 0xFF7283B8 : EDGE);
        if (golden) g.text(f, t, x + (w - f.width(t)) / 2, y + (h - 8) / 2, INK, false); else g.centeredText(f, t, x + w / 2, y + (h - 8) / 2, Rows.TEXT);
    }
    /** A project's picture, or a small sky with its first letter. */
    static void picture(GuiGraphicsExtractor g, Font f, int x, int y, int size, String url, String title) {
        Identifier p = Shop.picture(url);
        if (p != null) { g.blit(RenderPipelines.GUI_TEXTURED, p, x, y, 0, 0, size, size, size, size); return; }
        int[] m = MOODS[(title.hashCode() * 0x9E3779B1 >>> 19) % MOODS.length];
        g.fillGradient(x, y, x + size, y + size, m[0], m[1]);
        if (!title.isEmpty()) g.centeredText(f, title.substring(0, title.offsetByCodePoints(0, 1)).toUpperCase(Locale.ROOT), x + size / 2, y + size / 2 - 4, Rows.TEXT);
    }
    /** The Northstar, around the given middle. */
    static void star(GuiGraphicsExtractor g, int x, int y) {
        for (int i = 0; i <= 5; i++) {
            int half = i == 0 ? 2 : i < 3 ? 1 : 0;
            g.fill(x - half, y - i, x + half + 1, y - i + 1, 0xFFFFE3A6);
            g.fill(x - half, y + i, x + half + 1, y + i + 1, 0xFFE9A83C);
            g.fill(x - i, y - half, x - i + 1, y + half + 1, 0xFFFFD98C);
            g.fill(x + i, y - half, x + i + 1, y + half + 1, 0xFFE9A83C);
        }
    }
    static void progress(GuiGraphicsExtractor g, int x, int y, int right, double part) {
        g.fill(x, y, right, y + 3, 0xFF2A3560);
        g.fill(x, y, x + (int) ((right - x) * Math.max(0, Math.min(1, part))), y + 3, Rows.STAR);
    }
}