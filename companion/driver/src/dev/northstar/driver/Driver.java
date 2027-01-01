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
import net.minecraft.client.gui.components.AbstractScrollArea;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.components.events.ContainerEventHandler;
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
    private AbstractWidget widget(String label) { return find(screen(), label); }
    /** Also inside lists. */
    private static AbstractWidget find(ContainerEventHandler in, String label) {
        for (GuiEventListener c : in.children()) {
            if (c instanceof AbstractWidget w && w.visible && w.getMessage().getString().startsWith(label)) return w;
            if (c instanceof ContainerEventHandler k) { AbstractWidget w = find(k, label); if (w != null) return w; }
        }
        return null;
    }
    /** The video settings, scrolled to one of their options. The page before them no longer has it. */
    private void video(String label) throws Exception {
        press("Options...");
        wait("options", 5, () -> widget("Video Settings...") != null);
        if (on(() -> widget("See the stars") != null || widget("Keep visited land") != null)) throw new IllegalStateException("the switches are still among the options");
        press("Video Settings...");
        wait("switch " + label, 5, () -> widget(label) != null);
        // A widget has its place only once it was drawn: scroll on until it is in sight.
        for (int i = 0; i < 40; i++) {
            Thread.sleep(150);
            if (on(() -> { for (GuiEventListener c : screen().children()) if (c instanceof AbstractScrollArea l) { AbstractWidget w = widget(label); if (w.getY() >= l.getY() && w.getY() + w.getHeight() <= l.getY() + l.getHeight()) return true; l.setScrollAmount(l.scrollAmount() + 40); } return false; })) return;
        }
        throw new IllegalStateException("not in sight: " + label);
    }
    private void click(double x, double y) throws Exception { on(() -> { MouseButtonEvent e = new MouseButtonEvent(x, y, new MouseButtonInfo(InputConstants.MOUSE_BUTTON_LEFT, 0)); Screen s = screen(); s.mouseClicked(e, false); s.mouseReleased(e); return null; }); Thread.sleep(150); }
    private void press(String label) throws Exception { wait("button " + label, 10, () -> widget(label) != null && widget(label).active); double[] p = on(() -> { AbstractWidget w = widget(label); return new double[]{w.getX() + w.getWidth() / 2.0, w.getY() + w.getHeight() / 2.0}; }); click(p[0], p[1]); }
    /** Press somewhere inside a list, from its left or right edge. */
    private void in(String list, int x, int y) throws Exception { double[] p = on(() -> { AbstractWidget w = null; for (GuiEventListener c : screen().children()) if (c.getClass().getSimpleName().equals("Rows") && ((AbstractWidget) c).getMessage().getString().equals(list)) w = (AbstractWidget) c; return new double[]{x >= 0 ? w.getX() + x : w.getRight() + x, w.getY() + y}; }); click(p[0], p[1]); }
    /** Press the button of a row until the launcher's answer shows it. Rows are 39 high. */
    private void button(String list, int row, String what, BooleanSupplier done) throws Exception { for (int i = 0; i < 8 && !on(done::getAsBoolean); i++) { in(list, -30, 39 * row + 18); for (int k = 0; k < 30 && !on(done::getAsBoolean); k++) Thread.sleep(100); } if (!on(done::getAsBoolean)) throw new IllegalStateException("no effect: " + what); say("ok " + what); }
    private boolean idle() { return has("\"stage\"") && !has("\"status\":\"running\""); }
    private boolean waits(String part, String title) { var p = com.google.gson.JsonParser.parseString(String.valueOf(text())).getAsJsonObject().getAsJsonObject("pending"); for (var x : p.getAsJsonArray(part)) if (x.getAsJsonObject().get("title").getAsString().equals(title)) return true; return false; }
    private void results() throws Exception { wait("results", 20, () -> widget("Results") != null && has("\"profile\"")); Thread.sleep(1500); }
    private void type(String t) throws Exception { on(() -> { for (GuiEventListener c : screen().children()) if (c instanceof EditBox b) b.setValue(t); return null; }); }
    private static Object backdrop(String field) { try { Field f = Class.forName("dev.northstar.companion.Backdrop").getDeclaredField(field); f.setAccessible(true); return f.get(null); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }
    /** Only the picture that the window needs is in memory. A large window gets the large one, without a gap. */
    private void sizes() throws Exception {
        if (!(Boolean) backdrop("halfKept") || (Boolean) backdrop("fullKept") || backdrop("full") != null || backdrop("half") != null) throw new IllegalStateException("a small window should keep the small picture only");
        int w = mc().getWindow().getWidth(), h = mc().getWindow().getHeight();
        on(() -> { mc().getWindow().setWindowed(2560, 1440); return null; });
        Thread.sleep(60);
        shot("45-larger-at-once");
        say("window " + mc().getWindow().getWidth() + " x " + mc().getWindow().getHeight());
        wait("the large picture", 20, () -> (Boolean) backdrop("fullKept"));
        if (backdrop("full") != null || backdrop("half") != null) throw new IllegalStateException("a picture that nobody needs stayed in memory");
        shot("46-larger");
        on(() -> { mc().getWindow().setWindowed(w, h); return null; });
        Thread.sleep(500);
        shot("47-small-again");
        say("sizes good");
    }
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
        for (UUID id : ids) say("entry " + id.toString().replace("-", ""));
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
        // The player's own badge needs no list. The name above the head shows in third person only.
        Method mark = Class.forName("dev.northstar.companion.Badges").getDeclaredMethod("mark", UUID.class, net.minecraft.network.chat.Component.class), named = Class.forName("dev.northstar.companion.Badges").getDeclaredMethod("named", net.minecraft.world.entity.Entity.class);
        java.util.function.Function<UUID, Boolean> starred = id -> { try { return ((net.minecraft.network.chat.Component) mark.invoke(null, id, net.minecraft.network.chat.Component.literal("X"))).getString().indexOf(0xE000) >= 0; } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } };
        Supplier<Boolean> self = () -> { try { return (Boolean) named.invoke(null, mc().player); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } };
        must("the own name has the badge", on(() -> starred.apply(mc().player.getUUID())));
        must("nobody else has it here", on(() -> !starred.apply(ids[0]) && !starred.apply(ids[4])));
        must("no name in first person", on(() -> !self.get()));
        on(() -> { mc().options.keyPlayerList.setDown(true); return null; });
        shot("63-own-list");
        on(() -> { mc().options.keyPlayerList.setDown(false); mc().options.setCameraType(net.minecraft.client.CameraType.THIRD_PERSON_FRONT); return null; });
        Thread.sleep(700);
        must("a name in third person", on(self::get));
        shot("64-own-name");
        on(() -> { mc().options.setCameraType(net.minecraft.client.CameraType.FIRST_PERSON); return null; });
        if ("own".equals(System.getenv("NORTHSTAR_BADGE"))) { Thread.sleep(2000); must("nobody was looked up", seen().isEmpty()); return; }
        field("everywhere").setBoolean(null, true);
        wait("players looked up", 30, () -> { for (UUID id : ids) if (star(id) == null) return false; return true; });
        for (int i = 0; i < ids.length; i++) { say("badge " + names[i] + " " + star(ids[i])); if (star(ids[i]) != (i == 0 || i == 5)) throw new IllegalStateException(names[i] + " has the wrong badge"); }
        shot("61-names");
        on(() -> { mc().options.keyPlayerList.setDown(true); return null; });
        shot("62-list");
        on(() -> { mc().options.keyPlayerList.setDown(false); return null; });
    }

    // ---- practice times ----
    /** Another player who can hold up a shield, only in this game. */
    private static final class Partner extends RemotePlayer {
        boolean shield;
        Partner(net.minecraft.client.multiplayer.ClientLevel level) { super(level, new GameProfile(UUID.randomUUID(), "Partner")); }
        @Override public boolean isBlocking() { return shield; }
    }
    private static InputConstants.Key key(net.minecraft.client.KeyMapping k) { return InputConstants.getKey(k.saveString()); }
    /** Presses a real key: Minecraft acts on it in its next tick. */
    private void tap(net.minecraft.client.KeyMapping k) throws Exception { hold(k, true); Thread.sleep(20); hold(k, false); Thread.sleep(80); }
    private void hold(net.minecraft.client.KeyMapping k, boolean down) throws Exception { on(() -> { net.minecraft.client.KeyMapping.set(key(k), down); if (down) net.minecraft.client.KeyMapping.click(key(k)); return null; }); }
    private void slot(int n) throws Exception { on(() -> { mc().player.getInventory().setSelectedSlot(n); return null; }); Thread.sleep(70); }
    private void look(float pitch) throws Exception { on(() -> { mc().player.setXRot(pitch); return null; }); Thread.sleep(120); }
    private static Object of(Object o, String field) { try { Field f = o.getClass().getDeclaredField(field); f.setAccessible(true); return f.get(o); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }
    /** The last try of a move, as the player reads it. */
    private String last(int move) throws Exception { return on(() -> last0(move)); }
    private void hit(net.minecraft.world.entity.Entity e) throws Exception { on(() -> { var k = key(mc().options.keyAttack); net.minecraft.client.KeyMapping.set(k, true); mc().gameMode.attack(mc().player, e); net.minecraft.client.KeyMapping.set(k, false); return null; }); }
    private void until(String what, BooleanSupplier so) throws Exception { long end = System.currentTimeMillis() + 5000; while (!on(so::getAsBoolean)) { if (System.currentTimeMillis() > end) throw new IllegalStateException("never " + what); Thread.sleep(5); } }
    private void server(java.util.function.Consumer<net.minecraft.server.level.ServerPlayer> what) throws Exception { var s = on(() -> mc().getSingleplayerServer()); CompletableFuture<Void> done = new CompletableFuture<>(); s.execute(() -> { try { what.accept(s.getPlayerList().getPlayers().get(0)); done.complete(null); } catch (Throwable e) { done.completeExceptionally(e); } }); done.get(60, TimeUnit.SECONDS); Thread.sleep(250); }
    private void kit(net.minecraft.world.item.ItemStack... items) throws Exception { server(q -> { for (int i = 0; i < 9; i++) q.getInventory().setItem(i, i < items.length ? items[i] : net.minecraft.world.item.ItemStack.EMPTY); q.setHealth(q.getMaxHealth()); }); }
    private static net.minecraft.world.item.ItemStack some(net.minecraft.world.item.Item i, int n) { return new net.minecraft.world.item.ItemStack(i, n); }
    private void rise(double by) throws Exception { on(() -> { var me = mc().player; me.setPos(me.getX(), me.getY() + by, me.getZ()); return null; }); }
    private void ok(String name, int move, String like) throws Exception { String l = last(move); say(name + ": " + l); boolean so = l.matches(like); say((so ? "ok " : "WRONG ") + name); if (!so) { wrong.add(name); shot("wrong-" + move); } }
    private final java.util.List<String> wrong = new java.util.ArrayList<>();
    /** The moves of the other fighting styles, with real items in a real world. */
    private void styles(Partner who) throws Exception {
        var use = mc().options.keyUse;
        var forward = mc().options.keyUp;
        server(q -> q.setGameMode(net.minecraft.world.level.GameType.CREATIVE));
        ground();
        kit(some(net.minecraft.world.item.Items.NETHERITE_SWORD, 1), some(net.minecraft.world.item.Items.NETHERITE_AXE, 1), some(net.minecraft.world.item.Items.MACE, 1), some(net.minecraft.world.item.Items.WIND_CHARGE, 16), some(net.minecraft.world.item.Items.OBSIDIAN, 16), some(net.minecraft.world.item.Items.END_CRYSTAL, 16), some(net.minecraft.world.item.Items.RESPAWN_ANCHOR, 4), some(net.minecraft.world.item.Items.GLOWSTONE, 16), some(net.minecraft.world.item.Items.FISHING_ROD, 1));
        // Four hits in time, and one too early. The combo ends by itself.
        slot(0); Thread.sleep(900);
        for (int i = 0; i < 4; i++) { hit(who); Thread.sleep(800); }
        ok("hit timing", 4, "\\d+ \\| \\d+ \\| true \\| Weapon 100% ready");
        hit(who); Thread.sleep(150); hit(who);
        ok("too early", 4, ".*\\| -1 \\| false \\| Weapon \\d{1,2}% ready");
        Thread.sleep(3300);
        ok("combo", 5, "\\d+ \\| 5 \\| true \\| No hit for 3 s");
        // A sprint hit, forward let go and pressed again, and the next hit.
        hold(forward, true); Thread.sleep(60); on(() -> { mc().player.setSprinting(true); return null; }); hit(who);
        hold(forward, false); Thread.sleep(80); hold(forward, true); Thread.sleep(60); on(() -> { mc().player.setSprinting(true); return null; }); hit(who); hold(forward, false);
        ok("w-tap", 6, "\\d+ \\| \\d+ \\| true \\| Sprinting at your next hit");
        on(() -> { mc().player.setSprinting(false); return null; });
        slot(1); on(() -> { who.shield = true; return null; }); hit(who); on(() -> { who.shield = false; return null; }); slot(0); hit(who);
        ok("shield break", 7, "\\d+ \\| \\d+ \\| true \\| Weapon .*");
        // Wind charge, then the mace on the way down.
        ground(); on(() -> { mc().player.setXRot(-80); return null; }); slot(3); tap(use); rise(6); until("falling", () -> mc().player.fallDistance > 2.5); slot(2); hit(who);
        ok("wind charge smash", 8, "\\d+ \\| \\d+ \\| true \\| Fell .*");
        ok("swap to mace", 10, "\\d+ \\| \\d+ \\| true \\| Fell .*");
        // Gliding, then the elytra comes off.
        ground();
        server(q -> q.setItemSlot(net.minecraft.world.entity.EquipmentSlot.CHEST, some(net.minecraft.world.item.Items.ELYTRA, 1)));
        rise(25); until("falling", () -> mc().player.fallDistance > 0.5);
        on(() -> { mc().player.tryToStartFallFlying(); mc().player.connection.send(new net.minecraft.network.protocol.game.ServerboundPlayerCommandPacket(mc().player, net.minecraft.network.protocol.game.ServerboundPlayerCommandPacket.Action.START_FALL_FLYING)); return null; });
        until("gliding", () -> mc().player.isFallFlying()); Thread.sleep(300);
        server(q -> q.setItemSlot(net.minecraft.world.entity.EquipmentSlot.CHEST, net.minecraft.world.item.ItemStack.EMPTY));
        until("not gliding", () -> !mc().player.isFallFlying()); until("falling again", () -> mc().player.fallDistance > 2); hit(who);
        ok("elytra smash", 9, "\\d+ \\| \\d+ \\| true \\| Fell .*");
        // Obsidian, crystal, hit. Then a second crystal on the same obsidian. Then an anchor.
        server(q -> {
            // What the cart tests left behind.
            var at = net.minecraft.core.BlockPos.containing(who.getX(), 200, who.getZ() - 2.2);
            for (int x = -8; x <= 8; x++) for (int z = -8; z <= 8; z++) q.level().setBlockAndUpdate(at.offset(x, 0, z), net.minecraft.world.level.block.Blocks.AIR.defaultBlockState());
            for (var e : q.level().getEntities(q, q.getBoundingBox().inflate(40))) e.discard();
            q.connection.teleport(who.getX(), 200, who.getZ() - 2.2, 90f, 40f);
        });
        ground();
        slot(4); tap(use); slot(5); tap(use);
        if (on(Driver::near) == null) { shot("no-crystal"); say("at " + on(() -> mc().player.position() + " looking at " + mc().hitResult.getType() + " " + mc().hitResult.getLocation())); } until("a crystal", () -> near() != null); hit(on(Driver::near)); Thread.sleep(500);
        ok("obsidian crystal", 12, "\\d+ \\| \\d+ \\| true \\| Crystal \\+\\d+, hit \\+\\d+");
        until("no crystal", () -> near() == null); tap(use); until("a crystal", () -> near() != null); hit(on(Driver::near)); Thread.sleep(500);
        ok("crystal", 11, "\\d+ \\| \\d+ \\| true \\| Place and hit");
        shot("110-crystal");
        on(() -> { mc().player.setYRot(180); return null; }); look(40);
        slot(6); tap(use); slot(7); tap(use); slot(0); tap(use); Thread.sleep(500);
        ok("anchor", 13, "\\d+ \\| \\d+ \\| true \\| Glowstone \\+\\d+, set off \\+\\d+");
        slot(8); tap(use); slot(0); hit(who);
        ok("rod to hit", 15, "\\d+ \\| \\d+ \\| true \\| Weapon .*");
        // From here on with one bucket that empties, and real health.
        server(q -> { q.setGameMode(net.minecraft.world.level.GameType.SURVIVAL); q.connection.teleport(q.getX(), 200, q.getZ(), 90f, 60f); });
        kit(some(net.minecraft.world.item.Items.WATER_BUCKET, 1), some(net.minecraft.world.item.Items.TOTEM_OF_UNDYING, 1), net.minecraft.world.item.alchemy.PotionContents.createItemStack(net.minecraft.world.item.Items.SPLASH_POTION, net.minecraft.world.item.alchemy.Potions.STRONG_HEALING), some(net.minecraft.world.item.Items.ENDER_PEARL, 4), some(net.minecraft.world.item.Items.NETHERITE_SWORD, 1), some(net.minecraft.world.item.Items.BOW, 1), some(net.minecraft.world.item.Items.ARROW, 16));
        ground(); slot(0);
        // The water pushes the player, so the second click can miss it.
        for (int i = 0; i < 4 && last(16).equals("none"); i++) {
            server(q -> { q.getInventory().setItem(0, some(net.minecraft.world.item.Items.WATER_BUCKET, 1)); q.connection.teleport(who.getX(), 200, who.getZ() - 2.2, 90f, 60f); });
            Thread.sleep(1200); tap(use); tap(use);
        }
        ok("bucket pick-up", 16, "\\d+ \\| \\d+ \\| true \\| Water");
        // Whether the click falls into the few ticks above the ground is luck, so there are more tries.
        for (int i = 0; i < 4 && !last(17).contains("| true |"); i++) {
            server(q -> { q.setHealth(q.getMaxHealth()); q.getInventory().setItem(0, some(net.minecraft.world.item.Items.WATER_BUCKET, 1)); });
            Thread.sleep(1000); look(90); rise(12);
            until("close to the ground", () -> mc().player.fallDistance > 5 && mc().player.getY() < 203.8); double y = on(() -> mc().player.getY());
            hold(use, true); Thread.sleep(20); hold(use, false); Thread.sleep(700);
            say("clutch from " + y + ": " + last(17) + ", in the hand: " + on(() -> mc().player.getMainHandItem().toString()));
        }
        ok("water clutch", 17, "\\d+ \\| \\d+ \\| true \\| Fell .* blocks");
        tap(use); Thread.sleep(1200);
        // Hurt, then a potion at the feet.
        server(q -> q.hurtServer(q.level(), q.damageSources().magic(), 14f));
        slot(2); tap(use); Thread.sleep(700);
        ok("healing potion", 19, "\\d+ \\| \\d+ \\| true \\| After switching to it, healed .* hearts");
        // A deadly hit with a totem in the off hand, and the next one from the hotbar.
        server(q -> { q.setItemSlot(net.minecraft.world.entity.EquipmentSlot.OFFHAND, some(net.minecraft.world.item.Items.TOTEM_OF_UNDYING, 1)); });
        slot(4);
        Thread.sleep(1200); server(q -> { q.hurtServer(q.level(), q.damageSources().magic(), 500f); });
        slot(1); tap(mc().options.keySwapOffhand); Thread.sleep(300);
        ok("new totem", 14, "\\d+ \\| \\d+ \\| true \\| In your .* hand");
        slot(5); hold(use, true); Thread.sleep(1300); hold(use, false); Thread.sleep(100);
        ok("bow draw", 18, "\\d+ \\| \\d+ \\| true \\| Full power");
        server(q -> q.connection.teleport(who.getX(), 200, who.getZ() - 2.2, 0f, 5f)); ground(); slot(3); tap(use); Thread.sleep(1500); slot(4); hit(who);
        ok("pearl to hit", 20, "\\d+ \\| \\d+ \\| true \\| Weapon .*");
        shot("111-smp");
        server(q -> { q.setGameMode(net.minecraft.world.level.GameType.CREATIVE); q.setHealth(q.getMaxHealth()); q.connection.teleport(who.getX(), 200, who.getZ() - 2.2, 0f, 10f); });
        ground();
    }
    private static net.minecraft.world.entity.Entity near() { var mc = Minecraft.getInstance(); for (var e : mc.level.entitiesForRendering()) if (e instanceof net.minecraft.world.entity.boss.enderdragon.EndCrystal && e.isAlive() && e.distanceTo(mc.player) < 8) return e; return null; }
    private void ground() throws Exception { until("on the ground", () -> mc().player.onGround()); Thread.sleep(900); }
    private void practice() throws Exception {
        on(() -> { mc().options.pauseOnLostFocus = false; return null; });
        press("Play Demo World");
        wait("world", 240, () -> mc().level != null && mc().player != null && (screen() == null || widget("Continue Playing") != null));
        Thread.sleep(1500);
        on(() -> { mc().gui.setScreen(null); return null; });
        var s = on(() -> mc().getSingleplayerServer());
        CompletableFuture<Void> ready = new CompletableFuture<>();
        s.execute(() -> { try {
            var q = s.getPlayerList().getPlayers().get(0);
            var at = new net.minecraft.core.BlockPos(q.getBlockX(), 200, q.getBlockZ());
            for (int x = -12; x <= 12; x++) for (int z = -12; z <= 12; z++) s.overworld().setBlockAndUpdate(at.offset(x, -1, z), net.minecraft.world.level.block.Blocks.OBSIDIAN.defaultBlockState());
            q.setGameMode(net.minecraft.world.level.GameType.CREATIVE);
            var bow = new net.minecraft.world.item.ItemStack(net.minecraft.world.item.Items.BOW);
            bow.enchant(s.registryAccess().lookupOrThrow(net.minecraft.core.registries.Registries.ENCHANTMENT).getOrThrow(net.minecraft.world.item.enchantment.Enchantments.FLAME), 1);
            var items = java.util.List.of(net.minecraft.world.item.Items.RAIL, net.minecraft.world.item.Items.TNT_MINECART, net.minecraft.world.item.Items.BOW, net.minecraft.world.item.Items.CROSSBOW, net.minecraft.world.item.Items.NETHERITE_SWORD, net.minecraft.world.item.Items.NETHERITE_AXE, net.minecraft.world.item.Items.MACE, net.minecraft.world.item.Items.ARROW);
            for (int i = 0; i < items.size(); i++) q.getInventory().setItem(i, i == 2 ? bow : new net.minecraft.world.item.ItemStack(items.get(i), 1));
            q.connection.teleport(at.getX() + 0.5, 200, at.getZ() + 0.5, 0f, 40f);
            ready.complete(null); } catch (Throwable e) { ready.completeExceptionally(e); } });
        ready.get(60, TimeUnit.SECONDS);
        Thread.sleep(3000);
        on(() -> { mc().player.getAbilities().flying = false; mc().player.onUpdateAbilities(); return null; });
        ground();
        var use = mc().options.keyUse;
        // Rail, cart, and a burning arrow from the bow. The cart explodes.
        slot(0); tap(use);
        slot(1); tap(use);
        slot(2); hold(use, true); Thread.sleep(700); hold(use, false);
        Thread.sleep(150);
        shot("100-cart-waits");
        wait("the cart explodes", 5, () -> last0(0).contains("| true |"));
        say("insta cart: " + last(0));
        must("a real bow cart", last(0).matches("\\d+ \\| \\d+ \\| true \\| Rail, cart \\+\\d+, bow \\+\\d+"));
        shot("101-cart-worked");
        // Shot into the sky first. Whether it comes down on the cart is luck.
        Thread.sleep(500);
        look(-88); hold(use, true); Thread.sleep(500); hold(use, false); Thread.sleep(60);
        look(40); slot(0); tap(use); slot(1); tap(use);
        must("bow first", last(0).matches("\\d+ \\| \\d+ \\| (true|false) \\| Bow, rail \\+\\d+, cart \\+\\d+"));
        Thread.sleep(3200);
        say("insta cart: " + last(0));
        // The crossbow, loaded and then shot.
        slot(3); hold(use, true); Thread.sleep(1500); hold(use, false); Thread.sleep(150);
        must("loading is no shot", on(() -> net.minecraft.world.item.CrossbowItem.isCharged(mc().player.getMainHandItem())));
        on(() -> { mc().player.setYRot(90); return null; });
        slot(0); tap(use); slot(1); tap(use); slot(3); tap(use);
        say("crossbow cart: " + last(1));
        must("a crossbow cart", last(1).matches("\\d+ \\| \\d+ \\| false \\| Rail, cart \\+\\d+, crossbow \\+\\d+"));
        Thread.sleep(3200);
        must("without a fire it does not go off", last(1).contains("| false |") && last(1).endsWith("No explosion"));
        // Crits, and each reason why there was none.
        var who = on(() -> { var p = new Partner(mc().level); p.setId(-2000); p.setNoGravity(true); var me = mc().player; p.setPos(me.getX(), me.getY(), me.getZ() + 2.2); p.setYRot(180); p.setYHeadRot(180); mc().level.addEntity(p); me.setYRot(0); me.setXRot(10); return p; });
        slot(4);
        String none = last(2);
        ground(); hit(who);
        must("a hit from the ground is no try", last(2).equals(none));
        ground(); on(() -> { mc().player.jumpFromGround(); return null; }); Thread.sleep(120); hit(who);
        must("going up", last(2).endsWith("| false | Still going up"));
        ground(); on(() -> { mc().player.jumpFromGround(); return null; }); until("falling", () -> mc().player.fallDistance > 0.1); hit(who);
        say("crit: " + last(2));
        must("a crit", last(2).matches("\\d+ \\| \\d+ \\| true \\| Weapon 100% ready"));
        shot("102-crit");
        ground(); on(() -> { mc().player.jumpFromGround(); return null; }); until("falling", () -> mc().player.fallDistance > 0.1); on(() -> { mc().player.setSprinting(true); return null; }); hit(who); on(() -> { mc().player.setSprinting(false); return null; });
        must("sprinting", last(2).endsWith("| false | Still sprinting"));
        ground(); on(() -> { mc().player.jumpFromGround(); return null; }); Thread.sleep(150); hit(who); until("falling", () -> mc().player.fallDistance > 0.1); hit(who);
        say("too early: " + last(2));
        must("weapon not ready", last(2).matches(".*\\| false \\| Weapon \\d{1,2}% ready"));
        // A raised shield, the axe, and the mace on the way down. Then the same without the height.
        ground(); slot(5);
        on(() -> { who.shield = true; var me = mc().player; me.setPos(me.getX(), me.getY() + 5, me.getZ()); return null; });
        until("falling far", () -> mc().player.fallDistance > 2);
        hit(who); on(() -> { who.shield = false; mc().player.getInventory().setSelectedSlot(6); return null; }); Thread.sleep(60); hit(who);
        say("stun slam: " + last(3));
        must("a stun slam", last(3).matches("\\d+ \\| \\d+ \\| true \\| Fell \\d+\\.\\d blocks"));
        shot("103-slam");
        ground(); slot(5); on(() -> { who.shield = true; return null; }); hit(who); on(() -> { who.shield = false; return null; }); slot(6); hit(who);
        must("no smash from the ground", last(3).matches(".*\\| false \\| Fell only 0\\.0 blocks"));
        styles(who);
        must("all styles" + wrong, wrong.isEmpty());
        // The key, all pages, the place on the screen, and the button in the pause menu.
        on(() -> { net.minecraft.client.KeyMapping.click(InputConstants.getKey("key.keyboard.y")); return null; });
        wait("the screen", 5, () -> screen() != null && screen().getClass().getSimpleName().equals("PracticeScreen"));
        shot("104-insta");
        for (String t : new String[]{"Cart", "Crystal", "UHC", "Pot and SMP", "Mace", "Sword and axe"}) { press(t); shot("105-" + t.replace(' ', '-').toLowerCase()); }
        if (on(() -> widget("Show all tries") != null)) { press("Show all tries"); shot("105-table"); press("Show graphs"); }
        press("Combo"); shot("105-combo");
        press("Mace");
        press("While playing: Left");
        must("moved", on(() -> widget("While playing: Right") != null));
        press("Clear");
        wait("question", 5, () -> widget("Cancel") != null);
        shot("106-question");
        press("Cancel");
        must("nothing was deleted", !last(3).equals("none"));
        press("Clear"); press("Delete");
        must("deleted", last(3).equals("none") && !last(2).equals("none"));
        press("Done");
        ground(); slot(4); Thread.sleep(700); on(() -> { mc().player.jumpFromGround(); return null; }); until("falling", () -> mc().player.fallDistance > 0.1); hit(who);
        shot("107-right");
        on(() -> { mc().gui.setPauseScreen(false, false); return null; });
        wait("pause button", 5, () -> widget("Practice") != null);
        shot("108-pause");
        press("Practice");
        press("Done");
        must("back in the pause menu", on(() -> widget("Practice") != null));
        must("the key is in the controls", on(() -> { for (var k : mc().options.keyMappings) if (k.getName().startsWith("Practice")) return true; return false; }));
        Thread.sleep(6000);
    }
    private static String last0(int move) { try { Field f = Class.forName("dev.northstar.companion.Practice").getDeclaredField("LOGS"); f.setAccessible(true); var l = (java.util.List<?>) of(((Object[]) f.get(null))[move], "tries"); if (l.isEmpty()) return "none"; Object t = l.get(l.size() - 1); return l.size() + " | " + of(t, "ms") + " | " + of(t, "ok") + " | " + of(t, "note"); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } }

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
        video(button + now);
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
        turn("Keep visited land: ", "ON");
        int off = land("switched off");
        must("without the switch it is as the server sends it", !there(x, z) && on(Driver::kept) == 0 && off <= usual + 40 && on(() -> mc().options.getEffectiveRenderDistance()) == 8);
        shot("91-usual");
        turn("Keep visited land: ", "OFF");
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
        turn("See the stars: ", "ON");
        must("without See the stars it does nothing", on(() -> mc().options.getEffectiveRenderDistance()) == 8 && on(() -> { mc().gui.setPauseScreen(false, false); return true; }));
        Files.writeString(pair.resolve("end"), "");
    }

    /** Sodium's own page: opened as a player does, then clicked at the given places. */
    private void sodium() throws Exception {
        on(() -> { mc().gui.setPauseScreen(false, false); return null; });
        press("Options...");
        wait("options", 5, () -> widget("Video Settings...") != null);
        Thread.sleep(500);
        if (on(() -> widget("See the stars") != null)) throw new IllegalStateException("the switches are still among the options");
        shot("84-options");
        press("Video Settings...");
        Thread.sleep(1500);
        say("page " + on(() -> screen().getClass().getName() + " " + screen().width + " x " + screen().height));
        shot("85-sodium-0");
        int n = 0;
        for (String c : System.getProperty("northstar.clicks").split("_")) {
            String[] p = c.split("x");
            if (p.length != 2) continue;
            click(Integer.parseInt(p[0]), Integer.parseInt(p[1]));
            Thread.sleep(600);
            shot("85-sodium-" + ++n);
            say("after click " + n + ": distance " + on(() -> mc().options.getEffectiveRenderDistance()));
        }
        Thread.sleep(1500);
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
        if (System.getProperty("northstar.clicks") != null) { Thread.sleep(6000); sodium(); return; }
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
        say("far at rest: memory in use " + ((r.totalMemory() - r.freeMemory()) >> 20) + ", average fps " + f / 6 + String.format(java.util.Locale.ROOT, ", work per tick %.1f ms", s.getAverageTickTimeNanos() / 1e6));
        if (Boolean.getBoolean("northstar.measure")) return;
        int far = on(() -> mc().options.getEffectiveRenderDistance());
        say("far: the own world is asked for " + on(() -> mc().options.buildPlayerInformation().viewDistance()));
        // The real switch, inside the world: off, and on again.
        for (String now : new String[]{"ON", "OFF"}) {
            on(() -> { mc().gui.setPauseScreen(false, false); return null; });
            video("See the stars: " + now);
            if (now.equals("ON")) shot("81-video");
            press("See the stars: " + now);
            wait("switched", 5, () -> widget("See the stars: " + now) == null);
            on(() -> { mc().gui.setScreen(null); return null; });
            int want = now.equals("ON") ? mc().options.renderDistance().get() : far;
            wait("distance " + want, 20, () -> mc().options.getEffectiveRenderDistance() == want && s.getPlayerList().getViewDistance() == want);
            int last = -1;
            for (int i = 0; i < 24; i++) { Thread.sleep(2500); int n = on(() -> mc().level.getChunkSource().getLoadedChunksCount()); if (n == last) break; last = n; }
            Thread.sleep(3000);
            say("far after the switch: distance " + want + ", chunks " + last + ", fps " + on(() -> mc().getFps()));
            shot(now.equals("ON") ? "82-usual" : "83-far-again");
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
        results();
        if (on(() -> widget("Restart now")) != null) throw new IllegalStateException("a restart is offered for nothing");
        button("Results", 0, "one press installs", () -> waits("add", "Lantern") && waits("add", "Glowlib"));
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
            BooleanSupplier night = () -> { try { return (Boolean) Class.forName("dev.northstar.companion.Backdrop").getMethod("on").invoke(null); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } };
            boolean ours = night.getAsBoolean();
            if (ours) wait("picture read", 20, () -> { try { var f = Class.forName("dev.northstar.companion.Backdrop").getDeclaredField("ready"); f.setAccessible(true); return f.getBoolean(null); } catch (ReflectiveOperationException e) { throw new RuntimeException(e); } });
            say("mods button " + (widget("Mods") != null));
            shot(ours ? "40-ours" : "43-remembered");
            if (ours) { for (int i = 1; i <= 4; i++) { String l = new String[]{"Options", "Quit Game", "Play Demo", "\u2726"}[i - 1]; on(() -> { mc().setLastInputType(net.minecraft.client.InputType.KEYBOARD_TAB); screen().setFocused(widget(l)); return null; }); Thread.sleep(900 + 350 * i); shot("5" + i + "-sway"); } on(() -> { mc().setLastInputType(net.minecraft.client.InputType.MOUSE); screen().setFocused(null); return null; }); press("Options"); Thread.sleep(500); shot("41-ours-options"); on(() -> { screen().onClose(); return null; }); Thread.sleep(300); sizes(); }
            press("\u2726");
            wait("swapped", 5, () -> night.getAsBoolean() != ours);
            Thread.sleep(500);
            shot(ours ? "42-minecraft" : "44-ours-again");
            return;
        }
        if ("badge".equals(System.getenv("NORTHSTAR_DRIVER"))) { badges(); return; }
        if ("practice".equals(System.getenv("NORTHSTAR_DRIVER"))) { practice(); return; }
        if ("again".equals(System.getenv("NORTHSTAR_DRIVER"))) { again(); return; }
        if ("stars".equals(System.getenv("NORTHSTAR_DRIVER"))) { stars(); return; }
        if ("host".equals(System.getenv("NORTHSTAR_DRIVER"))) { host(); return; }
        if ("guest".equals(System.getenv("NORTHSTAR_DRIVER"))) { guest(); return; }
        if ("second".equals(System.getenv("NORTHSTAR_DRIVER"))) {
            press("Mods"); wait("state", 10, () -> has("\"installed\"")); press("Installed"); shot("20-after-restart");
            // Something else needs this one, so it asks first.
            type("glowlib"); Thread.sleep(400); in("Installed", -30, 18);
            wait("question", 10, () -> widget("Cancel") != null);
            shot("21-asks-first"); press("Cancel"); Thread.sleep(500);
            if (on(() -> waits("remove", "Glowlib"))) throw new IllegalStateException("removed without a yes");
            return;
        }
        if ("small".equals(System.getenv("NORTHSTAR_DRIVER"))) {
            press("Mods"); results(); shot("30-small-browse"); button("Results", 0, "install", () -> waits("add", "Lantern")); Thread.sleep(600); shot("31-small-ready");
            in("Results", 60, 18); Thread.sleep(1200); shot("32-small-details"); press("Back"); press("Installed"); Thread.sleep(600); shot("33-small-installed"); return;
        }
        shot("01-title");
        press("Mods");
        results();
        shot("02-browse");
        // Two presses, one after the other. The first one needs a second mod.
        in("Results", -30, 18);
        in("Results", -30, 39 * 3 + 18);
        Thread.sleep(500);
        shot("03-installing");
        wait("three files", 60, () -> idle() && waits("add", "Lantern") && waits("add", "Glowlib") && waits("add", "Cartographer"));
        Thread.sleep(700);
        shot("04-ready");
        button("Results", 3, "undo", () -> !waits("add", "Cartographer"));
        button("Results", 3, "install again", () -> waits("add", "Cartographer"));
        // Scrolling down brings the rest: 26 in all, 20 at a time.
        for (int i = 0; i < 6; i++) { on(() -> { AbstractWidget w = widget("Results"); w.mouseScrolled(w.getX() + 5, w.getY() + 5, 0, -50); return null; }); Thread.sleep(500); }
        shot("05-end-of-list");
        type("windowbox");
        Thread.sleep(1500);
        button("Results", 0, "install from the second page", () -> waits("add", "Windowbox"));
        on(() -> { screen().keyPressed(new KeyEvent(InputConstants.KEY_TAB, 0, 0)); return null; });
        in("Results", 60, 12);
        Thread.sleep(1000);
        shot("06-details");
        press("Back");
        press("Installed");
        Thread.sleep(500);
        shot("07-installed");
        type("keeper");
        Thread.sleep(300);
        button("Installed", 0, "remove", () -> waits("remove", "Keeper"));
        shot("08-removed");
        button("Installed", 0, "undo removal", () -> !waits("remove", "Keeper"));
        button("Installed", 0, "remove again", () -> waits("remove", "Keeper"));
        type("");
        // A resource pack can be used at once.
        press("Browse");
        press("Resource packs");
        type("soft");
        Thread.sleep(1300);
        button("Results", 0, "pack", () -> has("\"now\":true"));
        Thread.sleep(800);
        shot("09-pack");
        in("Results", -30, 18);
        wait("pack in use", 60, () -> mc().getResourcePackRepository().getSelectedIds().contains("file/soft.zip"));
        wait("reload", 120, () -> mc().gui.overlay() == null);
        Thread.sleep(1200);
        shot("10-pack-on");
        type("");
        press("Mods");
        Thread.sleep(1500);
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