package dev.northstar.driver;

import com.mojang.authlib.GameProfile;
import com.mojang.blaze3d.platform.InputConstants;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Type;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.PrivateKey;
import java.security.Signature;
import java.time.Instant;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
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
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.player.RemotePlayer;
import net.minecraft.util.SignatureValidator;
import net.minecraft.world.entity.player.ProfileKeyPair;
import net.minecraft.world.entity.player.ProfilePublicKey;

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
    /** Tick a result, and go on only when that many are ticked. */
    private void tick(int x, int y, int want) throws Exception { for (int i = 0; i < 12 && on(() -> widget("Review download (" + want + ")")) == null; i++) { in("Results", x, y); Thread.sleep(700); } if (on(() -> widget("Review download (" + want + ")")) == null) throw new IllegalStateException(want + " could not be ticked"); }
    private void type(String t) throws Exception { on(() -> { for (GuiEventListener c : screen().children()) if (c instanceof EditBox b) b.setValue(t); return null; }); }
    private void shot(String name) throws Exception { Thread.sleep(450); CompletableFuture<Void> done = new CompletableFuture<>(); mc().execute(() -> Screenshot.takeScreenshot(mc().gameRenderer.mainRenderTarget(), i -> { try { i.writeToFile(dir.resolve("shot-" + name + ".png")); done.complete(null); } catch (Exception e) { done.completeExceptionally(e); } finally { i.close(); } })); done.get(30, TimeUnit.SECONDS); say("shot " + name + " " + on(() -> screen() == null ? "none" : screen().getClass().getSimpleName() + " " + screen().width + "x" + screen().height)); }
    private boolean has(String s) { return String.valueOf(text()).contains(s); }
    /** The launcher's latest answer, read from the companion's own state. */
    private Object text() { try { var f = Class.forName("dev.northstar.companion.Shop").getDeclaredField("state"); f.setAccessible(true); return f.get(null); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }

    // ---- badges ----
    private static KeyPair keys() throws Exception { KeyPairGenerator g = KeyPairGenerator.getInstance("RSA"); g.initialize(2048); return g.generateKeyPair(); }
    /** What Mojang does for an account: signs its public key. */
    private static ProfileKeyPair account(KeyPair mojang, UUID id, KeyPair own, PrivateKey signsWith) throws Exception {
        Instant until = Instant.ofEpochMilli(System.currentTimeMillis() + 86_400_000L);
        byte[] k = own.getPublic().getEncoded();
        Signature s = Signature.getInstance("SHA256withRSA");
        s.initSign(mojang.getPrivate());
        s.update(ByteBuffer.allocate(24 + k.length).putLong(id.getMostSignificantBits()).putLong(id.getLeastSignificantBits()).putLong(until.toEpochMilli()).put(k).array());
        return new ProfileKeyPair(signsWith, new ProfilePublicKey(new ProfilePublicKey.Data(until, own.getPublic(), s.sign())), until);
    }
    private static Field field(String n) { try { Field f = Class.forName("dev.northstar.companion.Badges").getDeclaredField(n); f.setAccessible(true); return f; } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }
    private static Map<?, ?> seen() { try { return (Map<?, ?>) field("SEEN").get(null); } catch (IllegalAccessException e) { throw new RuntimeException(e); } }
    private static Boolean star(UUID id) { try { Object s = seen().get(id); if (s == null) return null; Method m = s.getClass().getDeclaredMethod("star"); m.setAccessible(true); return (Boolean) m.invoke(s); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }
    @SuppressWarnings("unchecked")
    private void badges() throws Exception {
        on(() -> { mc().options.pauseOnLostFocus = false; return null; });
        press("Play Demo World");
        wait("world", 240, () -> mc().level != null && mc().player != null && (screen() == null || widget("Continue Playing") != null));
        Thread.sleep(2500);
        KeyPair mojang = keys(), forger = keys(), aurora = keys(), orion = keys();
        String[] names = {"Aurora", "WrongRoot", "Borrowed", "Copied", "Nobody", "Orion"};
        UUID[] ids = new UUID[names.length];
        for (int i = 0; i < ids.length; i++) ids[i] = UUID.randomUUID();
        Method share = Class.forName("dev.northstar.companion.Badges").getDeclaredMethod("share", UUID.class, ProfileKeyPair.class);
        share.setAccessible(true);
        // Two honest players. The others: a key nobody vouches for, the entry of someone else, and a public key without its secret half.
        Map<UUID, ProfileKeyPair> all = new LinkedHashMap<>();
        all.put(ids[0], account(mojang, ids[0], aurora, aurora.getPrivate()));
        all.put(ids[1], account(forger, ids[1], forger, forger.getPrivate()));
        all.put(ids[2], account(mojang, ids[0], aurora, aurora.getPrivate()));
        all.put(ids[3], account(mojang, ids[3], keys(), forger.getPrivate()));
        all.put(ids[5], account(mojang, ids[5], orion, orion.getPrivate()));
        field("root").set(null, SignatureValidator.from(mojang.getPublic(), "SHA256withRSA"));
        for (Map.Entry<UUID, ProfileKeyPair> e : all.entrySet()) on(() -> { try { share.invoke(null, e.getKey(), e.getValue()); } catch (ReflectiveOperationException x) { throw new RuntimeException(x); } return null; });
        Thread.sleep(1500);
        on(() -> {
            mc().gui.setScreen(null);
            var me = mc().player;
            me.setNoGravity(true);
            me.setDeltaMovement(0, 0, 0);
            me.setPos(me.getX(), me.getY() + 25, me.getZ());
            me.setYRot(0);
            me.setXRot(0);
            try {
                for (Field f : ClientPacketListener.class.getDeclaredFields()) {
                    if (!(f.getGenericType() instanceof ParameterizedType t)) continue;
                    Type[] a = t.getActualTypeArguments();
                    boolean map = a.length == 2 && a[0] == UUID.class && a[1] == PlayerInfo.class, set = t.getRawType() == Set.class && a[0] == PlayerInfo.class;
                    if (!map && !set) continue;
                    f.setAccessible(true);
                    for (int i = 0; i < ids.length; i++) {
                        PlayerInfo p = new PlayerInfo(new GameProfile(ids[i], names[i]), false);
                        if (map) ((Map<Object, Object>) f.get(mc().getConnection())).put(ids[i], p); else ((Set<Object>) f.get(mc().getConnection())).add(p);
                    }
                }
            } catch (IllegalAccessException e) { throw new RuntimeException(e); }
            for (int i = 0; i < ids.length; i++) {
                RemotePlayer p = new RemotePlayer(mc().level, new GameProfile(ids[i], names[i]));
                p.setId(-1000 - i);
                p.setNoGravity(true);
                p.setPos(me.getX() + 3.6 - i * 1.45, me.getY() - 0.4 + (i % 2) * 0.9, me.getZ() + 5);
                p.setYRot(180);
                p.setYHeadRot(180);
                p.setYBodyRot(180);
                mc().level.addEntity(p);
            }
            return null;
        });
        Thread.sleep(1500);
        // In a world of their own, nobody is looked up.
        shot("60-own-world");
        if (!seen().isEmpty()) throw new IllegalStateException("players were looked up in a single-player world");
        field("everywhere").setBoolean(null, true);
        wait("players looked up", 30, () -> { for (UUID id : ids) if (star(id) == null) return false; return true; });
        for (int i = 0; i < ids.length; i++) { say("badge " + names[i] + " " + star(ids[i])); if (star(ids[i]) != (i == 0 || i == 5)) throw new IllegalStateException(names[i] + " has the wrong badge"); }
        shot("61-names");
        on(() -> { mc().options.keyPlayerList.setDown(true); return null; });
        shot("62-list");
        on(() -> { mc().options.keyPlayerList.setDown(false); return null; });
    }

    // ---- visited land, in two connected games ----
    private final Path pair = Path.of(System.getProperty("northstar.pair", "."));
    private int asked;
    /** Lets the other game do something, and waits until it is done. */
    private void ask(String what) throws Exception { int n = asked++; Files.writeString(pair.resolve("new-" + n), what); Files.move(pair.resolve("new-" + n), pair.resolve("ask-" + n)); for (int i = 0; i < 1200 && !Files.exists(pair.resolve("done-" + n)); i++) Thread.sleep(25); if (!Files.exists(pair.resolve("done-" + n))) throw new IllegalStateException("no answer to " + what); }
    private void host() throws Exception {
        on(() -> { mc().options.pauseOnLostFocus = false; return null; });
        press("Play Demo World");
        wait("world", 240, () -> mc().level != null && mc().player != null && (screen() == null || widget("Continue Playing") != null));
        Thread.sleep(1500);
        on(() -> { mc().gui.setScreen(null); return null; });
        var s = on(() -> mc().getSingleplayerServer());
        s.setUsesAuthentication(false);
        s.getConnection().startTcpServerListener(java.net.InetAddress.getLoopbackAddress(), Integer.getInteger("northstar.port"));
        Files.writeString(pair.resolve("open"), "");
        for (int n = 0, i = 0; i < 24000 && !Files.exists(pair.resolve("end")); i++) {
            if (!Files.exists(pair.resolve("ask-" + n))) { Thread.sleep(20); continue; }
            String[] a = Files.readString(pair.resolve("ask-" + n)).split(" ");
            CompletableFuture<Void> done = new CompletableFuture<>();
            s.execute(() -> { try {
                if (a[0].equals("to")) { var q = s.getPlayerList().getPlayerByName("Guest"); q.setGameMode(net.minecraft.world.level.GameType.SPECTATOR); q.connection.teleport(Double.parseDouble(a[1]), Double.parseDouble(a[2]), Double.parseDouble(a[3]), Float.parseFloat(a[4]), Float.parseFloat(a[5])); }
                else if (a[0].equals("nether") || a[0].equals("home")) s.getPlayerList().getPlayerByName("Guest").teleportTo(s.getLevel(a[0].equals("home") ? net.minecraft.world.level.Level.OVERWORLD : net.minecraft.world.level.Level.NETHER), Double.parseDouble(a[1]), Double.parseDouble(a[2]), Double.parseDouble(a[3]), java.util.Set.of(), 90f, 18f, true);
                else for (int x = 0; x < 16; x++) for (int z = 0; z < 16; z++) s.overworld().setBlockAndUpdate(new net.minecraft.core.BlockPos(Integer.parseInt(a[1]) * 16 + x, 130, Integer.parseInt(a[2]) * 16 + z), net.minecraft.world.level.block.Blocks.GOLD_BLOCK.defaultBlockState());
                done.complete(null); } catch (Throwable e) { done.completeExceptionally(e); } });
            done.get(60, TimeUnit.SECONDS);
            Files.writeString(pair.resolve("done-" + n++), "");
        }
        say("host: the other game left");
    }
    private static int kept() { try { Field f = Class.forName("dev.northstar.companion.Land").getDeclaredField("KEPT"); f.setAccessible(true); return ((java.util.Collection<?>) f.get(null)).size(); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }
    private boolean there(int x, int z) throws Exception { return on(() -> mc().level.getChunkSource().getChunk(x, z, net.minecraft.world.level.chunk.status.ChunkStatus.FULL, false) != null); }
    private boolean gold(int x, int z) throws Exception { return on(() -> mc().level.getBlockState(new net.minecraft.core.BlockPos(x * 16 + 8, 130, z * 16 + 8)).is(net.minecraft.world.level.block.Blocks.GOLD_BLOCK)); }
    private void must(String what, boolean so) { say((so ? "ok " : "WRONG ") + what); if (!so) throw new IllegalStateException(what); }
    private int land(String when) throws Exception { int n = on(() -> mc().level.getChunkSource().getLoadedChunksCount()); say("land " + when + ": chunks " + n + ", of them kept " + on(Driver::kept) + ", distance " + on(() -> mc().options.getEffectiveRenderDistance()) + ", fps " + on(() -> mc().getFps())); return n; }
    private void walk(int from, int to, int z, float yaw) throws Exception { for (int x = from; x != to; ) { x += Integer.signum(to - x); ask("to " + (x * 16 + 8) + " 170 " + (z * 16 + 8) + " " + yaw + " 18"); Thread.sleep(330); } Thread.sleep(3500); }
    private void turn(String button, String now) throws Exception {
        on(() -> { mc().gui.setPauseScreen(false, false); return null; });
        press("Options...");
        wait("switch " + button + now, 5, () -> widget(button + now) != null);
        shot("9" + (asked % 10) + "-options");
        press(button + now);
        wait("switched", 5, () -> widget(button + now) == null);
        on(() -> { mc().gui.setScreen(null); return null; });
        Thread.sleep(2500);
    }
    private void guest() throws Exception {
        for (int i = 0; i < 3000 && !Files.exists(pair.resolve("open")); i++) Thread.sleep(100);
        String at = "127.0.0.1:" + Integer.getInteger("northstar.port");
        on(() -> { mc().options.pauseOnLostFocus = false; net.minecraft.client.gui.screens.ConnectScreen.startConnecting(screen(), mc(), net.minecraft.client.multiplayer.resolver.ServerAddress.parseString(at), new net.minecraft.client.multiplayer.ServerData("Host", at, net.minecraft.client.multiplayer.ServerData.Type.OTHER), false, null); return null; });
        wait("connected", 120, () -> mc().level != null && mc().player != null && !mc().hasSingleplayerServer());
        Thread.sleep(2500);
        on(() -> { mc().gui.setScreen(null); return null; });
        int x = on(() -> (int) Math.floor(mc().player.getX()) >> 4), z = on(() -> (int) Math.floor(mc().player.getZ()) >> 4);
        ask("to " + (x * 16 + 8) + " 170 " + (z * 16 + 8) + " 90 18");
        Thread.sleep(6000);
        // What a server with 8 chunks sends. The first look can be too early for all of it.
        int usual = Math.max(329, land("at the start"));
        if (Boolean.getBoolean("northstar.nether")) {
            walk(x, x + 12, z, 90f);
            must("land is kept", on(Driver::kept) > 100);
            for (String where : new String[]{"nether", "home"}) {
                ask(where + " " + (x * 16 + 8) + " 170 " + (z * 16 + 8));
                wait(where, 60, () -> mc().level != null && mc().player != null && mc().level.dimension().equals(where.equals("home") ? net.minecraft.world.level.Level.OVERWORLD : net.minecraft.world.level.Level.NETHER));
                Thread.sleep(7000);
                must("nothing came along to " + where, land("in " + where) <= usual + 40 && on(Driver::kept) == 0);
                shot("95-" + where);
                walk(x, x + 10, z, 90f);
                must("new land is kept in " + where, there(x, z) && on(Driver::kept) > 100);
            }
            Files.writeString(pair.resolve("end"), "");
            return;
        }
        walk(x, x + 34, z, 90f);
        int more = land("34 chunks further");
        must("visited land stayed", there(x, z) && more > usual * 2 && on(Driver::kept) > usual);
        shot("90-kept");
        ask("gold " + (x + 2) + " " + z);
        Thread.sleep(2000);
        must("it looks as it was last seen", there(x + 2, z) && !gold(x + 2, z));
        turn("Keep visited land: ", "On");
        int off = land("switched off");
        must("without the switch it is as the server sends it", !there(x, z) && on(Driver::kept) == 0 && off <= usual + 40 && on(() -> mc().options.getEffectiveRenderDistance()) == 8);
        shot("91-usual");
        turn("Keep visited land: ", "Off");
        walk(x + 34, x, z, 270f);
        land("back at the start");
        must("the way back stayed, and the land here is up to date", there(x + 34, z) && gold(x + 2, z));
        shot("92-back");
        ask("to " + ((x + 60) * 16 + 8) + " 170 " + (z * 16 + 8) + " 90 18");
        Thread.sleep(6000);
        land("60 chunks away at once");
        must("60 chunks are still in view", there(x, z) && there(x + 34, z));
        ask("to " + ((x + 75) * 16 + 8) + " 170 " + (z * 16 + 8) + " 90 18");
        Thread.sleep(4000);
        land("75 chunks away");
        must("what is too far is gone, the rest stayed", !there(x, z) && there(x + 34, z));
        ask("to " + ((x + 400) * 16 + 8) + " 170 " + (z * 16 + 8) + " 90 18");
        Thread.sleep(6000);
        must("nothing is left behind", land("400 chunks away") <= usual + 40 && on(Driver::kept) == 0);
        ask("to " + ((x + 40) * 16 + 8) + " 170 " + (z * 16 + 8) + " 90 18");
        Thread.sleep(6000);
        must("nothing old came back", land("back again") <= usual + 40 && on(Driver::kept) == 0 && !there(x + 20, z));
        shot("93-fresh");
        turn("See the stars: ", "On");
        must("without See the stars it does nothing", on(() -> mc().options.getEffectiveRenderDistance()) == 8 && on(() -> { mc().gui.setPauseScreen(false, false); return true; }));
        Files.writeString(pair.resolve("end"), "");
    }

    // ---- far view ----
    private void stars() throws Exception {
        int most = Integer.getInteger("northstar.seconds", 100);
        say("far: a server is asked for " + on(() -> mc().options.buildPlayerInformation().viewDistance()));
        on(() -> { mc().options.pauseOnLostFocus = false; return null; });
        press("Play Demo World");
        wait("world", 240, () -> mc().level != null && mc().player != null && (screen() == null || widget("Continue Playing") != null));
        Thread.sleep(1500);
        on(() -> { mc().gui.setScreen(null); return null; });
        var s = on(() -> mc().getSingleplayerServer());
        s.execute(() -> { var q = s.getPlayerList().getPlayers().get(0); q.setGameMode(net.minecraft.world.level.GameType.SPECTATOR); q.connection.teleport(q.getX(), 190, q.getZ(), 150f, 14f); });
        long start = System.currentTimeMillis();
        int before = -1, still = 0;
        while (System.currentTimeMillis() - start < most * 1000L && still < 3) {
            Thread.sleep(5000);
            int n = on(() -> mc().level.getChunkSource().getLoadedChunksCount());
            Runtime r = Runtime.getRuntime();
            say("far " + (System.currentTimeMillis() - start) / 1000 + " s: chunks " + n + ", fps " + on(() -> mc().getFps()) + ", distance " + on(() -> mc().options.getEffectiveRenderDistance()) + ", server " + s.getPlayerList().getViewDistance() + ", memory " + ((r.totalMemory() - r.freeMemory()) >> 20) + " of " + (r.maxMemory() >> 20));
            still = n == before ? still + 1 : 0;
            before = n;
        }
        shot("80-far");
        System.gc();
        Thread.sleep(4000);
        Runtime r = Runtime.getRuntime();
        int f = 0; for (int i = 0; i < 6; i++) { Thread.sleep(1000); f += on(() -> mc().getFps()); }
        say("far at rest: memory in use " + ((r.totalMemory() - r.freeMemory()) >> 20) + ", average fps " + f / 6);
        int far = on(() -> mc().options.getEffectiveRenderDistance());
        say("far: the own world is asked for " + on(() -> mc().options.buildPlayerInformation().viewDistance()));
        // The real switch, inside the world: off, and on again.
        for (String now : new String[]{"On", "Off"}) {
            on(() -> { mc().gui.setPauseScreen(false, false); return null; });
            press("Options...");
            wait("switch", 5, () -> widget("See the stars: " + now) != null);
            if (now.equals("On")) shot("81-options");
            press("See the stars: " + now);
            wait("switched", 5, () -> widget("See the stars: " + now) == null);
            on(() -> { mc().gui.setScreen(null); return null; });
            int want = now.equals("On") ? mc().options.renderDistance().get() : far;
            wait("distance " + want, 20, () -> mc().options.getEffectiveRenderDistance() == want && s.getPlayerList().getViewDistance() == want);
            int last = -1;
            for (int i = 0; i < 24; i++) { Thread.sleep(2500); int n = on(() -> mc().level.getChunkSource().getLoadedChunksCount()); if (n == last) break; last = n; }
            Thread.sleep(3000);
            say("far after the switch: distance " + want + ", chunks " + last + ", fps " + on(() -> mc().getFps()));
            shot(now.equals("On") ? "82-usual" : "83-far-again");
        }
        say("far closing " + System.currentTimeMillis() / 1000);
    }

    // ---- restart ----
    private void again() throws Exception {
        on(() -> { mc().options.pauseOnLostFocus = false; return null; });
        press("Play Demo World");
        wait("world", 240, () -> mc().level != null && mc().player != null && (screen() == null || widget("Continue Playing") != null));
        Thread.sleep(2500);
        on(() -> { mc().gui.setScreen(null); mc().gui.setPauseScreen(false, false); return null; });
        press("Mods");
        wait("results", 15, () -> widget("Review download") != null && has("\"profile\""));
        Thread.sleep(1500);
        if (on(() -> widget("Restart now")) != null) throw new IllegalStateException("a restart is offered for nothing");
        for (int i = 0; i < 20 && !on(() -> widget("Review download").active); i++) { in("Results", -10, 9); Thread.sleep(600); }
        press("Review download");
        Thread.sleep(1200);
        press("Download");
        wait("queue", 60, () -> has("\"stage\"") && !has("\"status\":\"running\"") && has("glowlib"));
        wait("restart button", 10, () -> widget("Restart now") != null);
        shot("70-restart-button");
        press("Restart now");
        wait("question", 5, () -> widget("Keep playing") != null);
        shot("71-question");
        press("Keep playing");
        press("Restart now");
        wait("question again", 5, () -> widget("Keep playing") != null);
        say("pressing Restart");
        press("Restart now");
        Thread.sleep(60_000);
        throw new IllegalStateException("the game is still open");
    }
    private void back() throws Exception {
        wait("world again, without a press", 240, () -> mc().level != null && mc().player != null && mc().getSingleplayerServer() != null);
        Thread.sleep(4000);
        say("folder " + on(() -> mc().getSingleplayerServer().getWorldPath(net.minecraft.world.level.storage.LevelResource.ROOT).toAbsolutePath().normalize().getFileName().toString()));
        shot("72-back");
        // Now the way the launcher does it: by closing the window.
        Files.writeString(dir.resolve("close-me"), "x");
        Thread.sleep(60_000);
        throw new IllegalStateException("the game is still open");
    }

    private void run() throws Exception {
        while (mc() == null) Thread.sleep(200);
        if ("back".equals(System.getenv("NORTHSTAR_DRIVER"))) {
            for (String id : new String[]{"lantern", "glowlib"}) say("loaded " + id + " " + FabricLoader.getInstance().isModLoaded(id));
            back();
            return;
        }
        if ("server".equals(System.getenv("NORTHSTAR_DRIVER"))) { wait("server reached, without a press", 120, () -> Files.exists(dir.resolve("reached"))); shot("73-server"); return; }
        wait("title screen", 180, () -> screen() instanceof TitleScreen && mc().gui.overlay() == null);
        Thread.sleep(1500);
        StringBuilder loaded = new StringBuilder("loaded:");
        for (var m : FabricLoader.getInstance().getAllMods()) if (m.getContainingMod().isEmpty()) loaded.append(' ').append(m.getMetadata().getId());
        say(loaded.toString());
        if ("menu".equals(System.getenv("NORTHSTAR_DRIVER"))) {
            // Starts with our picture, goes to Minecraft's, shows another menu, and comes back.
            boolean ours = widget("Menu: NorthstarClient") != null;
            if (ours) wait("picture read", 20, () -> { try { var f = Class.forName("dev.northstar.companion.Backdrop").getDeclaredField("ready"); f.setAccessible(true); return f.getBoolean(null); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } });
            say("mods button " + (widget("Mods") != null));
            shot(ours ? "40-ours" : "43-remembered");
            if (ours) { for (int i = 1; i <= 4; i++) { String l = new String[]{"Options", "Quit Game", "Play Demo", "Menu"}[i - 1]; on(() -> { mc().setLastInputType(net.minecraft.client.InputType.KEYBOARD_TAB); screen().setFocused(widget(l)); return null; }); Thread.sleep(900 + 350 * i); shot("5" + i + "-sway"); } on(() -> { mc().setLastInputType(net.minecraft.client.InputType.MOUSE); screen().setFocused(null); return null; }); press("Options"); Thread.sleep(500); shot("41-ours-options"); on(() -> { screen().onClose(); return null; }); Thread.sleep(300); }
            press(ours ? "Menu: NorthstarClient" : "Menu: Minecraft");
            wait("swapped", 5, () -> widget(ours ? "Menu: Minecraft" : "Menu: NorthstarClient") != null);
            Thread.sleep(500);
            shot(ours ? "42-minecraft" : "44-ours-again");
            return;
        }
        if ("badge".equals(System.getenv("NORTHSTAR_DRIVER"))) { badges(); return; }
        if ("again".equals(System.getenv("NORTHSTAR_DRIVER"))) { again(); return; }
        if ("stars".equals(System.getenv("NORTHSTAR_DRIVER"))) { stars(); return; }
        if ("host".equals(System.getenv("NORTHSTAR_DRIVER"))) { host(); return; }
        if ("guest".equals(System.getenv("NORTHSTAR_DRIVER"))) { guest(); return; }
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
        tick(-10, 9, 1);
        tick(-10, 50, 2);
        press(">");
        Thread.sleep(1500);
        tick(-10, 9, 3);
        type("lantern");
        Thread.sleep(1500);
        tick(205, 9, 4);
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
        tick(205, 9, 1);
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