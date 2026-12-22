package dev.northstar.companion;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.resources.Identifier;

/** Flat buttons and sliders that go with the night sky. Only their background is drawn here: text, icons and clicks stay Minecraft's. */
public final class Cosmos {
    private static final int EDGE = 0x46568F, GOLD = 0xFFD27A;

    private Cosmos() { }

    /** Draws in place of one of Minecraft's button pictures and returns true, or leaves it to Minecraft. */
    public static boolean draw(GuiGraphicsExtractor g, Identifier sprite, int x, int y, int w, int h, int color) {
        if (!sprite.getNamespace().equals("minecraft") || !sprite.getPath().startsWith("widget/") || w < 4 || h < 4) return false;
        if (Minecraft.getInstance().gui.screen() instanceof Night.Look) return Night.widget(g, sprite.getPath(), x, y, w, h);
        if (!Backdrop.shown()) return false;
        double alpha = (color >>> 24) / 255.0;
        switch (sprite.getPath()) {
            case "widget/button", "widget/slider" -> box(g, x, y, w, h, 0x131B3C, 0.80, EDGE, alpha);
            case "widget/button_highlighted", "widget/slider_highlighted" -> box(g, x, y, w, h, 0x243163, 0.92, GOLD, alpha);
            case "widget/button_disabled" -> box(g, x, y, w, h, 0x0F1530, 0.60, 0x262F54, alpha);
            case "widget/text_field" -> box(g, x, y, w, h, 0x0B1024, 0.88, EDGE, alpha);
            case "widget/text_field_highlighted" -> box(g, x, y, w, h, 0x0B1024, 0.92, GOLD, alpha);
            case "widget/slider_handle" -> box(g, x, y, w, h, 0x5666AE, 1, 0x8FA6EC, alpha);
            case "widget/slider_handle_highlighted" -> box(g, x, y, w, h, 0xE9A83C, 1, GOLD, alpha);
            default -> { return false; }
        }
        return true;
    }
    private static void box(GuiGraphicsExtractor g, int x, int y, int w, int h, int fill, double strong, int edge, double alpha) { Night.box(g, x, y, w, h, color(fill, strong * alpha), color(edge, alpha)); }
    private static int color(int rgb, double alpha) { return (int) (255 * Math.max(0, Math.min(1, alpha))) << 24 | rgb; }
}