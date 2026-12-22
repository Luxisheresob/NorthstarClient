package dev.northstar.companion;

import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;

/** Buttons and sliders that go with the night sky. Only their background is drawn here: text, icons and clicks stay Minecraft's. */
public final class Cosmos {
    private static final int ICE = 0x9FC4FF, GOLD = 0xFFD98A, VIOLET = 0xB79BFF;
    /** How far each button has lit up, and when that was last looked at. Found by its place on the screen. */
    private static final Map<Long, double[]> LIT = new HashMap<>();

    private Cosmos() { }

    /** Draws in place of one of Minecraft's button pictures and returns true, or leaves it to Minecraft. */
    public static boolean draw(GuiGraphicsExtractor g, Identifier sprite, int x, int y, int w, int h, int color) {
        if (sprite.getNamespace().equals("minecraft") && Minecraft.getInstance().gui.screen() instanceof Night.Look) return Night.widget(g, sprite.getPath(), x, y, w, h);
        if (!Backdrop.shown() || !sprite.getNamespace().equals("minecraft") || !sprite.getPath().startsWith("widget/")) return false;
        double alpha = (color >>> 24) / 255.0;
        switch (sprite.getPath()) {
            case "widget/button" -> button(g, x, y, w, h, 1, false, alpha);
            case "widget/button_highlighted" -> button(g, x, y, w, h, 1, true, alpha);
            case "widget/button_disabled" -> button(g, x, y, w, h, 0.35, false, alpha);
            case "widget/text_field" -> field(g, x, y, w, h, false, alpha);
            case "widget/text_field_highlighted" -> field(g, x, y, w, h, true, alpha);
            case "widget/slider" -> button(g, x, y, w, h, 0.6, false, alpha);
            case "widget/slider_highlighted" -> button(g, x, y, w, h, 0.6, true, alpha);
            case "widget/slider_handle" -> handle(g, x, y, w, h, false, alpha);
            case "widget/slider_handle_highlighted" -> handle(g, x, y, w, h, true, alpha);
            default -> { return false; }
        }
        return true;
    }

    private static void button(GuiGraphicsExtractor g, int x, int y, int w, int h, double life, boolean over, double alpha) {
        if (w < 4 || h < 4 || alpha <= 0.01) return;
        double t = Backdrop.time(), lit = light(x, y, w, h, over);
        int seed = (x * 73 + y * 1999 + w * 31) & 0xFFFF;
        // The light that a chosen button gives off.
        for (int i = 1; i <= 4 && lit > 0.02; i++) g.outline(x - i, y - i, w + 2 * i, h + 2 * i, color(GOLD, alpha * lit * 0.42 / i));
        // The cloud drifts behind the button as if that were a window.
        double part = Math.min(3, Math.min(640.0 / w, 200.0 / h));
        int partW = Math.max(1, (int) (w * part)), partH = Math.max(1, (int) (h * part));
        float u = (float) ((1024 - partW) * (0.5 + 0.5 * Math.sin(t * 0.045 + seed))), v = (float) ((256 - partH) * (0.5 + 0.5 * Math.sin(t * 0.031 + seed * 1.7)));
        int shade = (int) (255 * Math.min(1, (0.88 + 0.12 * lit) * (0.60 + 0.40 * life)));
        g.blit(RenderPipelines.GUI_TEXTURED, Backdrop.NEBULA, x, y, u, v, w, h, partW, partH, 1024, 256, (int) (255 * alpha * (0.53 + 0.05 * life + 0.14 * lit)) << 24 | shade << 16 | shade << 8 | shade);
        // Edges: ice blue, and golden when chosen. Brighter at the top, where the Northstar is.
        int edge = mix(ICE, GOLD, lit);
        g.fill(x + 1, y, x + w - 1, y + 1, color(edge, alpha * life * (0.75 + 0.25 * lit)));
        g.fill(x + 1, y + h - 1, x + w - 1, y + h, color(mix(VIOLET, GOLD, lit), alpha * life * (0.45 + 0.50 * lit)));
        g.fill(x, y + 1, x + 1, y + h - 1, color(edge, alpha * life * (0.50 + 0.45 * lit)));
        g.fill(x + w - 1, y + 1, x + w, y + h - 1, color(edge, alpha * life * (0.50 + 0.45 * lit)));
        g.fill(x + 1, y + 1, x + w - 1, y + 2, color(0xFFFFFF, alpha * life * 0.10));
        if (life < 0.5) return;
        // Stars inside. Each has its own place and pace.
        int n = Math.max(2, w / 18);
        for (int i = 0; i < n; i++) {
            double a = part(seed + i * 37, 1), b = part(seed + i * 91, 2), flash = Math.pow(0.5 + 0.5 * Math.sin(t * (1.1 + a) + b * 40 + i), 4);
            star(g, x + 4 + (w - 8) * (i + a) / n, y + 3 + (h - 6) * b, (6 + 5 * a) * (0.6 + 0.4 * flash), 0, i % 3 == 0 ? VIOLET : 0xE6F0FF, alpha * (0.18 + 0.62 * flash) * (0.75 + 0.25 * lit));
        }
        // A light travels around the edge.
        double way = (t * 26 + seed) % (2.0 * (w + h));
        border(g, x, y, w, h, way, mix(0xDCEBFF, GOLD, lit), alpha * (0.70 + 0.30 * lit), 12 + 5 * lit);
        if (lit < 0.02) return;
        border(g, x, y, w, h, way + w + h, GOLD, alpha * lit, 14);
        double beat = 0.80 + 0.20 * Math.sin(t * 5);
        star(g, x + 1, y + 1, 22 * lit * beat, t * 0.5, GOLD, alpha * lit);
        star(g, x + w - 1, y + h - 1, 18 * lit * (1.6 - beat), -t * 0.5, 0xFFF1CF, alpha * lit);
        // A shooting star crosses the button.
        double run = t * 0.75 % 1.6;
        if (run < 1) {
            g.enableScissor(x + 1, y + 1, x + w - 1, y + h - 1);
            double head = x - 20 + (w + 60) * run, line = y + h * (0.25 + 0.35 * run), fade = alpha * lit * Math.sin(Math.PI * run);
            Backdrop.spark(g, head - 16, line, 44, 5, 0, 0xFFE9BE, fade);
            star(g, head, line, 11, 0, 0xFFFFFF, fade);
            g.disableScissor();
        }
    }
    /** Where text is typed: calm, so that it can be read. */
    private static void field(GuiGraphicsExtractor g, int x, int y, int w, int h, boolean over, double alpha) {
        double lit = light(x, -y - 1, w, h, over);
        g.fillGradient(x, y, x + w, y + h, color(0x070B1A, alpha * 0.90), color(0x111836, alpha * 0.90));
        g.outline(x, y, w, h, color(mix(0x5A6FB0, GOLD, lit), alpha));
        for (int i = 1; i <= 2 && lit > 0.02; i++) g.outline(x - i, y - i, w + 2 * i, h + 2 * i, color(GOLD, alpha * lit * 0.22 / i));
    }
    private static void handle(GuiGraphicsExtractor g, int x, int y, int w, int h, boolean over, double alpha) {
        double lit = light(x, -y - 1, w, h, over), t = Backdrop.time();
        int edge = mix(ICE, GOLD, lit);
        g.fillGradient(x, y, x + w, y + h, color(mix(0x3A4E9C, 0x8A6A2E, lit), alpha), color(mix(0x241F5C, 0x4C3563, lit), alpha));
        g.outline(x, y, w, h, color(edge, alpha));
        star(g, x + w / 2.0, y + h / 2.0, 15 + 5 * lit + 2 * Math.sin(t * 2.5), 0, edge, alpha * 0.9);
    }

    /** Lights up within a moment and goes out a little slower. */
    private static double light(int x, int y, int w, int h, boolean over) {
        if (LIT.size() > 400) LIT.clear();
        long now = System.nanoTime();
        double[] s = LIT.computeIfAbsent((x & 0xFFFFL) << 48 | (y & 0xFFFFL) << 32 | (w & 0xFFFFL) << 16 | h & 0xFFFFL, k -> new double[]{0, now});
        double passed = Math.min(0.1, (now - s[1]) / 1e9);
        // Not drawn for a while: this is a new screen, so it starts dark.
        if (now - s[1] > 500_000_000L) s[0] = 0;
        s[1] = now;
        s[0] = over ? Math.min(1, s[0] + passed / 0.14) : Math.max(0, s[0] - passed / 0.30);
        return s[0] * s[0] * (3 - 2 * s[0]);
    }
    private static void border(GuiGraphicsExtractor g, int x, int y, int w, int h, double way, int color, double k, double size) {
        double d = way % (2.0 * (w + h)), px, py;
        if (d < w) { px = x + d; py = y + 0.5; } else if (d < w + h) { px = x + w - 0.5; py = y + d - w; } else if (d < 2 * w + h) { px = x + 2 * w + h - d; py = y + h - 0.5; } else { px = x + 0.5; py = y + 2 * (w + h) - d; }
        star(g, px, py, size, 0, color, k);
    }
    private static void star(GuiGraphicsExtractor g, double x, double y, double size, double turn, int color, double k) { Backdrop.spark(g, x, y, size, size, turn, color, k); }
    private static double part(int n, int k) { n = (n * 374761393 + k * 668265263); n = (n ^ n >>> 13) * 1274126177; return ((n ^ n >>> 16) & 0xFFFF) / 65536.0; }
    private static int color(int rgb, double alpha) { return (int) (255 * Math.max(0, Math.min(1, alpha))) << 24 | rgb; }
    private static int mix(int a, int b, double k) {
        int r = (int) ((a >> 16 & 255) * (1 - k) + (b >> 16 & 255) * k), g = (int) ((a >> 8 & 255) * (1 - k) + (b >> 8 & 255) * k), u = (int) ((a & 255) * (1 - k) + (b & 255) * k);
        return r << 16 | g << 8 | u;
    }
}