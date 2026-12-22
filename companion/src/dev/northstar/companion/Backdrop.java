package dev.northstar.companion;

import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.NativeImage;
import java.awt.image.BufferedImage;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import javax.imageio.ImageIO;
import javax.imageio.stream.MemoryCacheImageInputStream;
import net.fabricmc.api.ClientModInitializer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import org.slf4j.LoggerFactory;

/** NorthstarClient's own picture behind the menus, in place of Minecraft's panorama, and the button that swaps them. */
public final class Backdrop implements ClientModInitializer {
    /** "northstar" or "minecraft": what the player chose last. Missing when the launcher's switch is off. */
    private static final String CHOICE = String.valueOf(System.getenv("NORTHSTAR_MENU"));
    private static final Identifier FULL = id("menu"), HALF = id("menu_half"), GLARE = id("glare");
    /** How far the picture moves from one side to the other, in its own pixels. It is 4K high. */
    private static final int SWAY = 380;
    private static final long START = System.nanoTime();

    /** @param kind 0 a small star, 1 a star of the path, 2 the Northstar */
    private record Star(int x, int y, int size, int kind, int color) { }
    private static List<Star> stars = List.of();
    private static NativeImage full, half, glare;
    private static boolean started, again, visible, fullKept, halfKept;
    /** fresh: both sizes were read and wait here. Only the one that the window needs is handed to the game; the other is let go. */
    private static volatile boolean ready, failed, fresh;
    private static boolean on = CHOICE.equals("northstar");
    private static int width, height;

    private static Identifier id(String name) { return Identifier.fromNamespaceAndPath("northstar_companion", name); }

    /** False while the menus look like Minecraft made them. */
    public static boolean on() { return on; }
    public static boolean offered() { return CHOICE.equals("northstar") || CHOICE.equals("minecraft"); }

    /** Reads the pictures ahead, so that they are there when the title screen opens. */
    @Override public void onInitializeClient() { if (on) prepare(); }

    private static void prepare() {
        if (started) return;
        started = true;
        load();
    }
    private static void load() {
        Thread t = new Thread(() -> { try { if (!ready) small(); pictures(); fresh = ready = true; } catch (IOException | RuntimeException | LinkageError e) { failed = !ready; LoggerFactory.getLogger("NorthstarClient").warn("The menu background could not be read, so Minecraft shows its own", e); } }, "NorthstarClient menu picture");
        t.setDaemon(true);
        t.start();
    }
    private static InputStream open(String name) throws IOException {
        // Fabric alone does not add a mod's pictures to the game, so they are read from the mod itself.
        InputStream in = Backdrop.class.getResourceAsStream("/assets/northstar_companion/" + name);
        if (in == null) throw new IOException("Missing: " + name);
        return in;
    }
    private static void pictures() throws IOException {
        BufferedImage p;
        try (InputStream in = open("menu.jpg")) { p = ImageIO.read(new MemoryCacheImageInputStream(in)); } // It closes the inner stream itself.
        width = p.getWidth();
        height = p.getHeight();
        full = new NativeImage(width, height, false);
        half = new NativeImage(width / 2, height / 2, false);
        int[] a = new int[width], b = new int[width];
        for (int y = 0; y + 1 < height; y += 2) {
            p.getRGB(0, y, width, 1, a, 0, width);
            p.getRGB(0, y + 1, width, 1, b, 0, width);
            for (int x = 0; x < width; x++) { full.setPixelABGR(x, y, turned(a[x])); full.setPixelABGR(x, y + 1, turned(b[x])); }
            for (int x = 0; x + 1 < width; x += 2) half.setPixelABGR(x / 2, y / 2, turned(mean(a[x], a[x + 1], b[x], b[x + 1])));
        }
    }
    private static void small() throws IOException {
        try (InputStream in = open("glare.png")) { glare = NativeImage.read(in); }
        List<Star> found = new ArrayList<>();
        try (InputStream in = open("stars.txt")) {
            for (String line : new String(in.readAllBytes(), StandardCharsets.UTF_8).split("\n")) {
                String[] w = line.trim().split(" ");
                if (w.length == 5 && !line.startsWith("#")) found.add(new Star(Integer.parseInt(w[0]), Integer.parseInt(w[1]), Integer.parseInt(w[2]), Integer.parseInt(w[3]), Integer.parseInt(w[4], 16)));
            }
        }
        stars = found;
    }
    private static int turned(int c) { return 0xFF000000 | (c & 255) << 16 | c & 0xFF00 | c >> 16 & 255; }
    private static int mean(int a, int b, int c, int d) {
        int even = (a & 0xFF00FF) + (b & 0xFF00FF) + (c & 0xFF00FF) + (d & 0xFF00FF) + 0x20002, green = (a >> 8 & 255) + (b >> 8 & 255) + (c >> 8 & 255) + (d >> 8 & 255) + 2;
        return even >> 2 & 0xFF00FF | green >> 2 << 8;
    }

    /** Fills the screen and returns true, or leaves it to Minecraft. */
    public static boolean draw(GuiGraphicsExtractor g, int w, int h, boolean title) {
        if (!on || failed || w < 1 || h < 1) return false;
        prepare();
        if (!ready) { g.fill(0, 0, w, h, 0xFF14203F); return true; }
        // The part of the picture that is seen: as large as fits the window's shape, with room at the sides to sway.
        double scale = Math.min((double) (width - SWAY) / w, (double) height / h);
        int partW = (int) (w * scale), partH = (int) (h * scale);
        boolean moves = moves();
        double t = time();
        float u = (float) ((width - partW) / 2.0 + Math.sin(t * 2 * Math.PI / 24) * SWAY / 2), v = (height - partH) / 2f;
        // In a small window the half-size picture is the sharper one: the stars would flicker in the other.
        boolean small = partW > 1.6 * Minecraft.getInstance().getWindow().getWidth();
        if (!(small ? halfKept : fullKept)) hand(small);
        // After a change of the window size, the other picture is read again. Until then this one does.
        small = small ? halfKept : !fullKept;
        int d = small ? 2 : 1;
        g.blit(RenderPipelines.GUI_TEXTURED, small ? HALF : FULL, 0, 0, u / d, v / d, w, h, partW / d, partH / d, width / d, height / d);
        lit();
        for (int i = 0; i < stars.size(); i++) shine(g, stars.get(i), i, t, moves, u, v, scale);
        // Calm enough to read on: the sky steps back behind the buttons, and further back on pages full of them.
        if (title) g.fillGradient(0, 0, w, h, 0x700B1024, 0xA00B1024); else g.fillGradient(0, 0, w, h, 0xC80B1024, 0xE00B1024);
        return true;
    }

    private static void hand(boolean small) {
        if (!fresh) { if (!again) { again = true; load(); } return; }
        fresh = false;
        if (small) { Pictures.keep(HALF, half, true); halfKept = true; full.close(); } else { Pictures.keep(FULL, full, true); fullKept = true; half.close(); }
        full = half = null;
    }

    /** Someone who stopped Minecraft's panorama does not want this to move either. */
    private static boolean moves() { return Minecraft.getInstance().options.panoramaSpeed().get() > 0; }
    private static double time() { return moves() ? (System.nanoTime() - START) / 1e9 : 0; }
    /** True while buttons get the night look: in the menus, and in the pause menu and what it opens. Chests and the like stay Minecraft's. */
    static boolean shown() {
        if (!lit()) return false;
        if (Minecraft.getInstance().level == null) return true;
        Screen s = Minecraft.getInstance().gui.screen();
        return s != null && !(s instanceof AbstractContainerScreen<?>);
    }
    /** True once the pictures can be drawn with. A game that starts inside a world never shows the title screen, so they are handed over here. */
    static boolean lit() {
        if (!on || failed || !ready) return false;
        if (!visible) { Pictures.keep(GLARE, glare, true); glare = null; visible = true; }
        return true;
    }

    private static void shine(GuiGraphicsExtractor g, Star s, int i, double t, boolean moves, float u, float v, double scale) {
        double x = (s.x - u) / scale, y = (s.y - v) / scale, own = i * 2.399963;
        // Small stars flash now and then, each at its own pace. The path breathes, and the Northstar never goes out.
        double wave = moves ? 0.5 + 0.5 * Math.sin(t * 2 * Math.PI / (s.kind == 0 ? 4.5 + i % 7 * 0.8 : s.kind == 1 ? 5 + i : 6) + own) : 0.5;
        double k = s.kind == 0 ? 0.10 + 0.90 * Math.pow(wave, 5) : s.kind == 1 ? 0.15 + 0.60 * wave * wave : 0.45 + 0.45 * wave;
        ray(g, s, x, y, s.size / scale * (0.65 + 0.35 * k), 0, k);
        if (s.kind == 2) ray(g, s, x, y, s.size / scale * (0.45 + 0.20 * (1 - wave)), t * 0.07 + 0.4, 0.55 * (1 - 0.6 * wave));
    }
    private static void ray(GuiGraphicsExtractor g, Star s, double x, double y, double size, double turn, double k) {
        int alpha = (int) (255 * Math.max(0, Math.min(1, k)));
        if (alpha < 3) return;
        g.pose().pushMatrix();
        g.pose().translate((float) x, (float) y);
        g.pose().rotate((float) turn);
        g.pose().scale((float) (size / 2), (float) (size / 2));
        g.blit(RenderPipelines.GUI_TEXTURED, GLARE, -1, -1, 0, 0, 2, 2, 512, 512, 512, 512, alpha << 24 | s.color);
        g.pose().popMatrix();
    }
    /** The small button on the title screen, left of the Mods button if that is there. */
    public static Button button(Screen from) {
        int right = from.width - 6 - (ModScreen.offered() ? 64 : 0);
        return Button.builder(Component.literal("\u2726"), b -> {
            on = !on;
            JsonObject q = Shop.op("menu");
            q.addProperty("plain", !on);
            Link.MAIN.ask(q).whenComplete((a, e) -> b.setTooltip(tip(e == null && Shop.flag(a, "ok") ? "Saved for this profile." : "The launcher is closed, so this lasts until you close Minecraft.")));
        }).bounds(right - 20, 6, 20, 20).tooltip(tip("")).build();
    }
    private static Tooltip tip(String more) { return Tooltip.create(Component.literal(("Menu look: " + (on ? "NorthstarClient" : "Minecraft") + ". Press to swap. " + more).trim())); }
}