package dev.northstar.companion;

import com.google.gson.JsonObject;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import net.minecraft.server.level.ChunkTaskPriorityQueue;

/**
 * "See the stars": the world is shown up to 64 chunks away, twice as far as Minecraft allows. It lies on top of the
 * game's own render distance, which stays as the player set it. A server still decides how much of its world it sends;
 * see Land for what was sent earlier.
 */
public final class Stars {
    /** The furthest view with this mod, and the furthest that Minecraft allows. */
    public static final int FAR = 64, USUAL = 32;
    /** "on" or "off" as saved for this profile, how many chunks its memory limit is enough for, and "on" or "off" for Land. */
    static final String[] TOLD = String.valueOf(System.getenv("NORTHSTAR_STARS")).split(" ");
    private static volatile boolean on = TOLD[0].equals("on");
    static final int REACH = TOLD.length > 1 && TOLD[1].matches("\\d{1,2}") ? Math.min(FAR, Integer.parseInt(TOLD[1])) : USUAL;
    private static volatile int server;

    private Stars() { }

    static boolean on() { return on; }
    static int server() { return server; }

    /** How far a world may be loaded. Another mod can be in the way of one of the changes, and then everything stays as Minecraft made it. */
    public static int room() { return ChunkTaskPriorityQueue.PRIORITY_LEVEL_COUNT > FAR + 4 ? FAR : USUAL; }

    /** How far to look, where the game would use the player's own setting. */
    private static int far(int own) { return on ? Math.max(own, REACH) : own; }
    /** For a world on this computer. */
    public static int load(int own) { return Math.min(far(own), Math.max(own, room())); }
    /** What a server is asked for. More than 32 chunks is something no server sends, and no other game asks for. */
    public static int ask(int own) { return Minecraft.getInstance().hasSingleplayerServer() ? load(own) : Math.min(far(own), Math.max(own, USUAL)); }
    /** The same, but not further than the server sends, unless visited land stays in view. */
    public static int seen(int own) { int f = far(own); return server > 0 && !Land.active() ? Math.min(f, server) : f; }
    public static void server(int distance) { server = distance; }

    public static Button button(Screen from) {
        return Button.builder(label(), b -> {
            on = !on;
            b.setMessage(label());
            // Tells the server how much to send. The world on this computer follows by itself.
            Minecraft.getInstance().options.broadcastOptions();
            Land.changed();
            JsonObject q = Shop.op("stars");
            q.addProperty("on", on);
            Link.MAIN.ask(q).whenComplete((a, e) -> b.setTooltip(tip(e == null && Shop.flag(a, "ok") ? "Saved for this profile." : "The launcher is closed, so this lasts until you close Minecraft.")));
        }).bounds(from.width - 6 - 130, 6, 130, 20).tooltip(tip("")).build();
    }
    private static Component label() { return Component.literal("See the stars: " + (on ? "On" : "Off")); }
    private static Tooltip tip(String more) { return Tooltip.create(Component.literal(("Shows your worlds up to " + REACH + " chunks away. " + (REACH < FAR ? "With a higher memory limit in the launcher it is " + FAR + ". " : "") + "Servers decide themselves how far they send. " + more).trim())); }
}
