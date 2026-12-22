package dev.northstar.companion;

import it.unimi.dsi.fastutil.longs.LongOpenHashSet;
import java.lang.ref.WeakReference;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ClientChunkCache;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.chat.CommonComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.game.ClientboundForgetLevelChunkPacket;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.chunk.status.ChunkStatus;

/**
 * "Keep visited land": a server sends only the land near the player, and tells the game to forget it later. With this
 * switch the game keeps showing it, as it was last seen, up to the distance of "See the stars". It is never saved, asks
 * the server for nothing, and players and animals in it are gone as always. Everything here runs on the game's own thread.
 */
public final class Land {
    private static volatile boolean on = Stars.TOLD.length > 2 && Stars.TOLD[2].equals("on");
    /** Another mod for the same thing. Only one of them can keep the land. */
    private static final boolean OTHER = FabricLoader.getInstance().isModLoaded("bobby");
    /** Land that the server has let go of and that is still shown. */
    private static final LongOpenHashSet KEPT = new LongOpenHashSet();
    private static WeakReference<ClientChunkCache> world = new WeakReference<>(null);
    /** The middle of the stored land, and how far it reaches. */
    private static int middleX, middleZ, range;
    private static boolean leaving;
    private static Button shown;

    private Land() { }

    static boolean active() { return on && !OTHER && Stars.on() && !Minecraft.getInstance().hasSingleplayerServer(); }
    private static long key(int x, int z) { return (long) x << 32 | z & 0xffffffffL; }
    private static void enter(ClientChunkCache c) { if (world.get() != c) { world = new WeakReference<>(c); KEPT.clear(); middleX = middleZ = 0; } }

    /** How much land the game has room for. */
    public static int room(int usual) { return range = active() ? Math.max(usual, Stars.REACH + 3) : usual; }

    /** The server no longer sends this land. True if it stays in view. */
    public static boolean keep(ChunkPos at) {
        Minecraft mc = Minecraft.getInstance();
        if (!mc.isSameThread() || leaving || mc.level == null || !active()) return false;
        ClientChunkCache c = mc.level.getChunkSource();
        int x = at.getMinBlockX() >> 4, z = at.getMinBlockZ() >> 4;
        enter(c);
        if (c.getChunk(x, z, ChunkStatus.FULL, false) == null) return false;
        KEPT.add(key(x, z));
        return true;
    }
    /** The server sent it again, so it is up to date. */
    public static void arrived(ChunkPos at) { KEPT.remove(key(at.getMinBlockX() >> 4, at.getMinBlockZ() >> 4)); }

    /** The player went on. What is now too far away has to go before the game loses track of it. */
    public static void move(ClientChunkCache c, int x, int z) {
        enter(c);
        if (active() || !KEPT.isEmpty()) {
            for (int a = middleX - range; a <= middleX + range; a++) {
                boolean gone = Math.abs(a - x) > range;
                for (int b = middleZ - range; b <= middleZ + range; b++) {
                    // In a row that stays, only its ends can be too far away. After one step that is one place, not the whole row.
                    if (!gone && Math.abs(b - z) <= range) { b = z + range; continue; }
                    if (c.getChunk(a, b, ChunkStatus.FULL, false) != null) forget(a, b);
                }
            }
        }
        middleX = x;
        middleZ = z;
    }
    private static void forget(int x, int z) {
        KEPT.remove(key(x, z));
        ClientPacketListener c = Minecraft.getInstance().getConnection();
        if (c == null) return;
        leaving = true;
        // The game's own way, so that light and other mods know about it as well.
        try { c.handleForgetLevelChunk(new ClientboundForgetLevelChunkPacket(new ChunkPos(x, z))); } finally { leaving = false; }
    }

    /** One of the two switches was pressed. */
    static void changed() {
        if (shown != null) shown.active = Stars.on();
        Minecraft mc = Minecraft.getInstance();
        if (mc.level == null) return;
        ClientChunkCache c = mc.level.getChunkSource();
        enter(c);
        if (!active()) for (long k : KEPT.toLongArray()) forget((int) (k >> 32), (int) k);
        if (Stars.server() > 0) c.updateViewRadius(Stars.server());
    }

    static final String NAME = "Keep visited land";
    static boolean on() { return on; }
    static String about() { return OTHER ? "The mod Bobby already does this." : "On servers, land you have been to stays in view. Needs See the stars. Some servers may not allow this."; }

    static void set(boolean want, Button button) {
        if (want == on) return;
        on = want;
        changed();
        Stars.save("land", want, button);
    }
    public static Button button() {
        shown = Button.builder(CommonComponents.optionStatus(Component.literal(NAME), on), b -> { set(!on, b); b.setMessage(CommonComponents.optionStatus(Component.literal(NAME), on)); }).size(150, 20).tooltip(Tooltip.create(Component.literal(about()))).build();
        shown.active = Stars.on();
        return shown;
    }
}
