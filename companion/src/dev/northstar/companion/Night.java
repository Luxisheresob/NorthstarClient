package dev.northstar.companion;

import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;

/** The look of NorthstarClient's own screens: the launcher's night, drawn with the game's means. */
final class Night {
    static final int LINE = 0xFF3A4874;
    /** Skies for pictures that are missing: above, below. The same seven moods as in the launcher. */
    private static final int[][] MOODS = {{0xFF101A45, 0xFF4F7CC8}, {0xFF1C1547, 0xFF9C5CB4}, {0xFF0C2342, 0xFF35A09A}, {0xFF261A4C, 0xFFD0787A}, {0xFF14224F, 0xFFC79A66}, {0xFF0E1F3F, 0xFF559FC8}, {0xFF17173F, 0xFF6A70D4}};

    private Night() { }

    /** The background: our sky, also inside a world, and a veil that keeps the text readable. */
    static void sky(GuiGraphicsExtractor g, int w, int h) {
        if (Minecraft.getInstance().level != null) Backdrop.draw(g, w, h);
        g.fillGradient(0, 0, w, h, 0xB00B1024, 0x8C070B1A);
    }

    /** A filled box whose corners are cut by one pixel. */
    private static void box(GuiGraphicsExtractor g, int x, int y, int w, int h, int above, int below, int line) {
        g.fillGradient(x + 1, y + 1, x + w - 1, y + h - 1, above, below);
        g.fill(x + 1, y, x + w - 1, y + 1, line);
        g.fill(x + 1, y + h - 1, x + w - 1, y + h, line);
        g.fill(x, y + 1, x + 1, y + h - 1, line);
        g.fill(x + w - 1, y + 1, x + w, y + h - 1, line);
        g.fill(x + 1, y + 1, x + w - 1, y + 2, 0x14FFFFFF);
    }
    static void panel(GuiGraphicsExtractor g, int x, int y, int right, int bottom) { box(g, x, y, right - x, bottom - y, 0xDC18224A, 0xDC0A0F22, 0xFF33406E); }
    static void card(GuiGraphicsExtractor g, int x, int y, int w, int h, boolean on, boolean over) {
        if (on) { g.outline(x - 1, y - 1, w + 2, h + 2, 0x40FFD27A); }
        box(g, x, y, w, h, over ? 0xE6293668 : 0xD81B264E, over ? 0xE61C2750 : 0xD8111833, on ? Rows.STAR : over ? 0xFF6F83C4 : 0xFF2F3B66);
        if (on) g.fillGradient(x + 1, y + 1, x + w - 1, y + h - 1, 0x26FFD27A, 0x08FFD27A);
    }
    /** A word on its own colour. Returns where it ends. */
    static int pill(GuiGraphicsExtractor g, Font f, String t, int x, int y, int color, int right) {
        if (t.isEmpty() || x + Math.min(24, f.width(t) + 6) > right) return x;
        String s = Rows.fit(f, t, right - x - 6);
        int w = f.width(s) + 6;
        g.fill(x + 1, y - 2, x + w - 1, y + 9, 0x30000000 | color & 0xFFFFFF);
        g.fill(x, y - 1, x + 1, y + 8, 0x30000000 | color & 0xFFFFFF);
        g.fill(x + w - 1, y - 1, x + w, y + 8, 0x30000000 | color & 0xFFFFFF);
        g.text(f, s, x + 3, y, color);
        return x + w;
    }
    static void checkbox(GuiGraphicsExtractor g, int x, int y, boolean on, boolean over) {
        box(g, x, y, 10, 10, on ? 0xFFFFDF9A : 0xFF0B1024, on ? 0xFFE9A83C : 0xFF141C3A, on ? 0xFFFFE9BC : over ? Rows.TEXT : 0xFF7283B8);
        if (!on) return;
        int ink = 0xFF22180A;
        for (int i = 0; i < 2; i++) g.fill(x + 2 + i, y + 4 + i, x + 3 + i, y + 6 + i, ink);
        for (int i = 0; i < 4; i++) g.fill(x + 4 + i, y + 6 - i, x + 5 + i, y + 8 - i, ink);
    }
    /** A project's picture, or a small sky with its first letter. */
    static void picture(GuiGraphicsExtractor g, Font f, int x, int y, int size, String url, String title) {
        Identifier p = Shop.picture(url);
        if (p != null) g.blit(RenderPipelines.GUI_TEXTURED, p, x, y, 0, 0, size, size, size, size);
        else {
            int seed = title.hashCode() * 0x9E3779B1;
            int[] m = MOODS[(seed >>> 19) % MOODS.length];
            g.fillGradient(x, y, x + size, y + size, m[0], m[1]);
            for (int i = 0; i < 6; i++) { int n = seed >>> i * 4 ^ i * 0x2F1B; int sx = x + 2 + (n & 0xFFFF) % (size - 4), sy = y + 2 + (n >>> 5 & 0xFFFF) % (size / 4); g.fill(sx, sy, sx + 1, sy + 1, i % 2 == 0 ? 0xC0FFFFFF : 0x70FFFFFF); }
            if (!title.isEmpty()) g.centeredText(f, title.substring(0, title.offsetByCodePoints(0, 1)).toUpperCase(Locale.ROOT), x + size / 2, y + size / 2 - 4, Rows.TEXT);
        }
        // Soft corners, on any picture.
        for (int[] c : new int[][]{{0, 0}, {size - 1, 0}, {0, size - 1}, {size - 1, size - 1}}) g.fill(x + c[0], y + c[1], x + c[0] + 1, y + c[1] + 1, 0xFF18214A);
    }
    /** The Northstar, with its light when the pictures are there. Around the given middle. */
    static void star(GuiGraphicsExtractor g, int x, int y) {
        if (Backdrop.lit()) Backdrop.spark(g, x + 0.5, y + 0.5, 30, 30, 0, 0xFFC35A, 0.85);
        for (int i = 0; i <= 5; i++) {
            int half = i == 0 ? 2 : i < 3 ? 1 : 0;
            g.fill(x - half, y - i, x + half + 1, y - i + 1, i < 2 ? 0xFFFFF0CC : 0xFFFFD98C);
            g.fill(x - half, y + i, x + half + 1, y + i + 1, 0xFFE9A83C);
            g.fill(x - i, y - half, x - i + 1, y + half + 1, 0xFFFFD98C);
            g.fill(x + i, y - half, x + i + 1, y + half + 1, 0xFFE9A83C);
        }
        g.fill(x - 1, y - 1, x + 2, y + 2, 0xFFFFF6DE);
    }
    /** The line at the top. */
    static void head(GuiGraphicsExtractor g, int w, int h) { g.fillGradient(0, 0, w, h, 0xC0131B3C, 0x60131B3C); g.fill(0, h, w, h + 1, 0x803A4874); }
    static void progress(GuiGraphicsExtractor g, int x, int y, int right, double part) {
        g.fill(x, y, right, y + 5, 0xFF0B1024);
        g.outline(x, y, right - x, 5, LINE);
        int end = x + 1 + (int) ((right - x - 2) * Math.max(0, Math.min(1, part)));
        if (end <= x + 1) return;
        g.fillGradient(x + 1, y + 1, end, y + 4, 0xFFFFE3A6, 0xFFE9A83C);
        if (Backdrop.lit()) Backdrop.spark(g, end, y + 2.5, 18, 18, 0, 0xFFE9BE, 0.8);
    }
}
