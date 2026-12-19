package dev.northstar.companion;

import com.google.gson.JsonObject;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.world.level.storage.LevelResource;

/**
 * Where the player is: a world on this computer, a server, or nowhere. The launcher remembers it while the game runs,
 * so that a restart can lead back there. It goes to the launcher on this computer and nowhere else.
 */
public final class Place {
    private static String told = "";
    private static long next, again;

    private Place() { }

    static JsonObject here() {
        JsonObject o = Shop.op("place");
        Minecraft mc = Minecraft.getInstance();
        if (mc.level == null) return o;
        if (mc.hasSingleplayerServer()) {
            o.addProperty("world", mc.getSingleplayerServer().getWorldPath(LevelResource.ROOT).toAbsolutePath().normalize().getFileName().toString());
        } else {
            ServerData s = mc.getCurrentServer();
            // Realms have no address of their own.
            if (s != null && !s.isRealm()) o.addProperty("server", s.ip);
        }
        return o;
    }
    /** For the player to read. The address of a server is not shown, in case someone watches. */
    static String name() {
        JsonObject o = here();
        if (o.has("world")) return "your world";
        if (!o.has("server")) return "";
        String n = Minecraft.getInstance().getCurrentServer().name;
        return n == null || n.isBlank() ? "the server" : n;
    }

    public static void tick() {
        long now = System.currentTimeMillis();
        if (now < next || !Link.started()) return;
        next = now + 1000;
        JsonObject o = here();
        String s = o.toString();
        // Now and then once more, because the launcher may have been closed and opened.
        if (s.equals(told) && now < again) return;
        told = s;
        again = now + 30_000;
        Link.MAIN.ask(o).exceptionally(e -> { told = ""; next = System.currentTimeMillis() + 5000; return null; });
    }
}
