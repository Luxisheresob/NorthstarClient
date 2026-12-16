package dev.northstar.driver;

import com.mojang.blaze3d.platform.InputConstants;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import java.util.function.Supplier;
import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Screenshot;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.input.MouseButtonInfo;

/** Test only: presses the real buttons in a real game and takes pictures. Never part of a release. */
public final class Driver implements ClientModInitializer {
    private final Minecraft mc() { return Minecraft.getInstance(); }
    private final Path dir = FabricLoader.getInstance().getGameDir();

    @Override public void onInitializeClient() {
        Thread t = new Thread(() -> {
            try { run(); say("DONE"); } catch (Throwable e) { say("FAILED " + e); for (StackTraceElement s : e.getStackTrace()) if (s.getClassName().contains("northstar")) say("  at " + s); try { shot("failed"); } catch (Throwable x) { } }
            mc().execute(() -> mc().stop());
        }, "driver");
        t.setDaemon(true);
        t.start();
    }
    private void say(String s) { try { Files.writeString(dir.resolve("driver.log"), s + "\n", StandardOpenOption.CREATE, StandardOpenOption.APPEND); } catch (Exception e) { throw new RuntimeException(e); } }
    private <T> T on(Supplier<T> f) throws Exception { CompletableFuture<T> r = new CompletableFuture<>(); mc().execute(() -> { try { r.complete(f.get()); } catch (Throwable e) { r.completeExceptionally(e); } }); return r.get(60, TimeUnit.SECONDS); }
    private void wait(String what, int seconds, BooleanSupplier ready) throws Exception { long end = System.currentTimeMillis() + seconds * 1000L; while (!on(ready::getAsBoolean)) { if (System.currentTimeMillis() > end) throw new IllegalStateException("waited too long for " + what); Thread.sleep(100); } say("ok " + what); }
    private Screen screen() { return mc().gui.screen(); }
    private AbstractWidget widget(String label) { for (GuiEventListener c : screen().children()) if (c instanceof AbstractWidget w && w.visible && w.getMessage().getString().startsWith(label)) return w; return null; }
    private void click(double x, double y) throws Exception { on(() -> { MouseButtonEvent e = new MouseButtonEvent(x, y, new MouseButtonInfo(InputConstants.MOUSE_BUTTON_LEFT, 0)); Screen s = screen(); s.mouseClicked(e, false); s.mouseReleased(e); return null; }); Thread.sleep(150); }
    private void press(String label) throws Exception { wait("button " + label, 10, () -> widget(label) != null && widget(label).active); double[] p = on(() -> { AbstractWidget w = widget(label); return new double[]{w.getX() + w.getWidth() / 2.0, w.getY() + w.getHeight() / 2.0}; }); click(p[0], p[1]); }
    /** Press somewhere inside a list, from its left or right edge. */
    private void in(String list, int x, int y) throws Exception { double[] p = on(() -> { AbstractWidget w = null; for (GuiEventListener c : screen().children()) if (c.getClass().getSimpleName().equals("Rows") && ((AbstractWidget) c).getMessage().getString().equals(list)) w = (AbstractWidget) c; return new double[]{x >= 0 ? w.getX() + x : w.getRight() + x, w.getY() + y}; }); click(p[0], p[1]); }
    private void type(String t) throws Exception { on(() -> { for (GuiEventListener c : screen().children()) if (c instanceof EditBox b) b.setValue(t); return null; }); }
    private void shot(String name) throws Exception { Thread.sleep(450); CompletableFuture<Void> done = new CompletableFuture<>(); mc().execute(() -> Screenshot.takeScreenshot(mc().gameRenderer.mainRenderTarget(), i -> { try { i.writeToFile(dir.resolve("shot-" + name + ".png")); done.complete(null); } catch (Exception e) { done.completeExceptionally(e); } finally { i.close(); } })); done.get(30, TimeUnit.SECONDS); say("shot " + name + " " + on(() -> screen() == null ? "none" : screen().getClass().getSimpleName() + " " + screen().width + "x" + screen().height)); }
    private boolean has(String s) { return String.valueOf(text()).contains(s); }
    /** The launcher's latest answer, read from the companion's own state. */
    private Object text() { try { var f = Class.forName("dev.northstar.companion.Shop").getDeclaredField("state"); f.setAccessible(true); return f.get(null); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }

    private void run() throws Exception {
        while (mc() == null) Thread.sleep(200);
        wait("title screen", 180, () -> screen() instanceof TitleScreen && mc().gui.overlay() == null);
        Thread.sleep(1500);
        StringBuilder loaded = new StringBuilder("loaded:");
        for (var m : FabricLoader.getInstance().getAllMods()) if (m.getContainingMod().isEmpty()) loaded.append(' ').append(m.getMetadata().getId());
        say(loaded.toString());
        if ("second".equals(System.getenv("NORTHSTAR_DRIVER"))) { press("Mods"); wait("state", 10, () -> has("\"installed\"")); press("Installed"); shot("20-after-restart"); return; }
        if ("small".equals(System.getenv("NORTHSTAR_DRIVER"))) {
            press("Mods"); wait("state", 10, () -> has("\"installed\"")); Thread.sleep(1500); in("Results", -14, 9); in("Results", -14, 50); shot("30-small-find");
            press("Review download"); Thread.sleep(1000); shot("31-small-review"); press("Download"); wait("queued", 60, () -> has("\"stage\"") && !has("\"status\":\"running\"")); Thread.sleep(800);
            press("Installed"); Thread.sleep(400); shot("32-small-installed"); press("Pending"); Thread.sleep(400); shot("33-small-pending"); return;
        }
        shot("01-title");
        press("Mods");
        wait("results", 15, () -> widget("Review download") != null && has("\"profile\""));
        Thread.sleep(1500);
        shot("02-find");
        in("Results", -10, 9);
        in("Results", -10, 50);
        press(">");
        Thread.sleep(700);
        in("Results", -10, 9);
        type("lantern");
        Thread.sleep(1300);
        in("Results", 205, 9);
        shot("03-selected-across-pages");
        on(() -> { screen().keyPressed(new KeyEvent(InputConstants.KEY_TAB, 0, 0)); return null; });
        in("Results", 60, 12);
        Thread.sleep(800);
        shot("04-details");
        press("Back");
        press("Review download");
        Thread.sleep(1200);
        shot("05-review");
        press("Download");
        Thread.sleep(400);
        shot("06-downloading");
        wait("queue of four files", 60, () -> has("\"stage\"") && !has("\"status\":\"running\"") && has("glowlib"));
        Thread.sleep(700);
        shot("07-pending");
        press("Installed");
        Thread.sleep(500);
        in("Installed", 205, 9);
        shot("08-installed");
        press("Review removal");
        Thread.sleep(800);
        shot("09-review-removal");
        press("Queue removal");
        Thread.sleep(1000);
        shot("10-removal-pending");
        // A resource pack can be used at once.
        press("Find");
        press("Mods");
        wait("packs", 10, () -> widget("Resource packs") != null);
        type("soft");
        Thread.sleep(1300);
        in("Results", 205, 9);
        press("Review download");
        Thread.sleep(800);
        shot("11-pack-review");
        press("Download");
        wait("pack waiting", 30, () -> has("\"now\":true"));
        Thread.sleep(1500);
        shot("12-pack-use-now");
        Files.writeString(dir.resolve("apply-pack"), "x");
        int rows = on(() -> { var l = com.google.gson.JsonParser.parseString(String.valueOf(text())).getAsJsonObject().getAsJsonObject("pending").getAsJsonArray("add"); return l.size(); });
        on(() -> { AbstractWidget w = widget("Pending changes"); w.mouseScrolled(w.getX() + 5, w.getY() + 5, 0, -50); return null; });
        wait("pack in use", 60, () -> {
            if (mc().getResourcePackRepository().getSelectedIds().contains("file/soft.zip")) return true;
            AbstractWidget w = widget("Pending changes");
            // Its row is found by trying: only a pack reacts to a press on its second line.
            if (w != null && mc().gui.overlay() == null) for (int y = 4; y < w.getHeight(); y += 8) { MouseButtonEvent e = new MouseButtonEvent(w.getX() + 12, w.getY() + y, new MouseButtonInfo(InputConstants.MOUSE_BUTTON_LEFT, 0)); w.mouseClicked(e, false); }
            return false;
        });
        wait("reload", 120, () -> mc().gui.overlay() == null);
        Thread.sleep(1200);
        shot("13-pack-on");
        // The curated collection.
        press("Modrinth");
        Thread.sleep(1500);
        press("Resource packs");
        press("Shaders");
        Thread.sleep(800);
        type("");
        Thread.sleep(1500);
        shot("14-curated");
        // In a world: the button in the pause menu.
        press("Done");
        press("Play Demo World");
        wait("world", 240, () -> mc().level != null && screen() == null || screen() != null && mc().level != null && widget("Continue Playing") != null);
        Thread.sleep(3000);
        on(() -> { mc().gui.setScreen(null); mc().gui.setPauseScreen(false, false); return null; });
        wait("pause menu", 20, () -> widget("Mods") != null);
        shot("15-pause");
        press("Mods");
        Thread.sleep(1500);
        shot("16-in-world");
        // The launcher goes away.
        Files.writeString(dir.resolve("close-launcher"), "x");
        wait("offline", 20, () -> text() == null);
        press("Installed");
        Thread.sleep(600);
        shot("17-offline");
        Files.writeString(dir.resolve("open-launcher"), "x");
        wait("online again", 30, () -> text() != null);
        Thread.sleep(700);
        shot("18-back");
    }
}