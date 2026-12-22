package dev.northstar.companion;

import com.google.gson.JsonObject;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.network.chat.CommonComponents;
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

    static final String NAME = "See the stars";
    static String about() { return "Shows up to " + REACH + " chunks in your own worlds. Lowers your FPS." + (REACH < FAR ? " For " + FAR + ", raise the memory limit in the launcher." : ""); }

    /** @param button to say so if the choice could not be saved, or null */
    static void set(boolean want, Button button) {
        if (want == on) return;
        on = want;
        // Tells the server how much to send. The world on this computer follows by itself.
        Minecraft.getInstance().options.broadcastOptions();
        Land.changed();
        save("stars", want, button);
    }
    static void save(String what, boolean on, Button button) {
        JsonObject q = Shop.op(what);
        q.addProperty("on", on);
        Link.MAIN.ask(q).whenComplete((a, e) -> { if (button != null && (e != null || !Shop.flag(a, "ok"))) button.setTooltip(Tooltip.create(Component.literal("Not saved, because the launcher is closed. This lasts until you close Minecraft."))); });
    }
    public static Button button() {
        return Button.builder(CommonComponents.optionStatus(Component.literal(NAME), on), b -> { set(!on, b); b.setMessage(CommonComponents.optionStatus(Component.literal(NAME), on)); }).size(150, 20).tooltip(Tooltip.create(Component.literal(about()))).build();
    }
}
