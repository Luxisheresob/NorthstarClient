package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.NativeImage;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;
import net.fabricmc.loader.api.FabricLoader;
import net.fabricmc.loader.api.ModContainer;
import net.fabricmc.loader.api.metadata.ModOrigin;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.resources.Identifier;
import net.minecraft.server.packs.repository.PackRepository;

/** What the screens share. Everything here runs on the game's main thread; it stays while screens open and close. */
final class Shop {
    static final String[] KINDS = {"mod", "resource_pack", "shader"}, KIND_NAMES = {"Mods", "Resource packs", "Shaders"};

    /** Latest answer to "state", or null while the launcher can't be reached. */
    static JsonObject state;
    static boolean asked;
    static String note = "";
    static boolean noteGood;
    private static long noteUntil, next;
    private static boolean waiting;
    private static long jobSeen = -1;
    private static int jobKind;

    // What the player typed and ticked.
    static int kind, source, sort, page;
    static String words = "", category = "";
    private static final List<Map<String, JsonObject>> picks = List.of(new LinkedHashMap<>(), new LinkedHashMap<>(), new LinkedHashMap<>());
    static final Set<String> removals = new LinkedHashSet<>();

    private Shop() { }

    static boolean online() { return state != null; }
    static Map<String, JsonObject> picks() { return picks.get(kind); }
    /** Entries without a project are kept under their name, so that the launcher can explain why they can't be installed. */
    static String key(JsonObject hit) { String p = text(hit, "project"); return p.isEmpty() ? "name:" + text(hit, "title") : p; }

    static void say(boolean good, String t) { noteGood = good; note = t; noteUntil = System.currentTimeMillis() + (good ? 6000 : 15000); }
    static String note() { return System.currentTimeMillis() < noteUntil ? note : ""; }

    static JsonObject op(String name) { JsonObject o = new JsonObject(); o.addProperty("op", name); return o; }
    /** Ask the launcher. Errors it reports are shown; `then` only sees good answers. */
    static void ask(JsonObject question, Consumer<JsonObject> then, Consumer<String> failed) {
        Link.MAIN.ask(question).whenComplete((a, e) -> {
            if (e != null) { state = null; failed.accept(CLOSED); } else if (!flag(a, "ok")) failed.accept(text(a, "error")); else then.accept(a);
        });
    }
    static void ask(JsonObject question, Consumer<JsonObject> then) { ask(question, then, w -> say(false, w)); }
    static final String CLOSED = "The NorthstarClient launcher is closed, so nothing can be changed from here.";

    static void refresh() { next = 0; tick(); }
    /** Called every tick while one of the screens is open. */
    static void tick() {
        long now = System.currentTimeMillis();
        if (waiting || now < next) return;
        if (!Link.started()) { asked = true; return; }
        waiting = true;
        next = now + (busy() ? 250 : online() ? 2000 : 5000);
        Link.MAIN.ask(op("state")).whenComplete((a, e) -> {
            waiting = false;
            asked = true;
            state = e == null && flag(a, "ok") ? a : null;
            if (state != null) job();
        });
    }
    private static void job() {
        JsonObject j = object(state, "job");
        if (j == null) return;
        long id = j.get("id").getAsLong();
        String s = text(j, "status");
        if (s.equals("running") || id == jobSeen) return;
        boolean first = jobSeen >= 0 || started;
        jobSeen = id;
        if (!first) return;
        started = false;
        switch (s) {
            case "done" -> { picks.get(jobKind).clear(); say(true, jobKind == 0 ? "Downloaded and checked. Pending restart." : "Downloaded and checked. See pending changes."); }
            case "cancelled" -> say(true, "The download was stopped. Nothing was queued.");
            default -> say(false, text(j, "error"));
        }
    }
    private static boolean started;
    static void started() { started = true; jobKind = kind; refresh(); }
    static boolean busy() { JsonObject j = object(state, "job"); return j != null && text(j, "status").equals("running"); }

    static JsonArray pending(String part) { JsonObject p = object(state, "pending"); return p == null ? new JsonArray() : list(p, part); }
    static int pendingCount() { return pending("add").size() + pending("remove").size() + pending("enable").size(); }

    private static final Set<String> applying = new LinkedHashSet<>();
    /** Resource packs are the one thing Minecraft itself can load again while it runs, so it is asked to do that. */
    static void applyNow(JsonObject item) {
        if (!applying.add(text(item, "id"))) return;
        JsonObject q = op("apply_now");
        q.addProperty("id", text(item, "id"));
        ask(q, a -> {
            applying.remove(text(item, "id"));
            refresh();
            if (!text(a, "kind").equals("resource_pack")) { say(true, "Added. Choose it in the shader menu of Iris."); return; }
            Minecraft mc = Minecraft.getInstance();
            PackRepository packs = mc.getResourcePackRepository();
            packs.reload();
            if (!packs.addPack("file/" + text(a, "file"))) { say(false, "The pack was added, but Minecraft does not list it. Look in Options, Resource Packs."); return; }
            // Saves the choice and reloads through the game's own loading screen.
            mc.options.updateResourcePacks(packs);
            say(true, text(item, "title") + " is on. Minecraft reloads its resources.");
        }, w -> { applying.remove(text(item, "id")); say(false, w); });
    }

    /** Mods this game really runs with. Needs no launcher. */
    static List<JsonObject> loaded() {
        List<JsonObject> out = new ArrayList<>();
        for (ModContainer m : FabricLoader.getInstance().getAllMods()) {
            if (m.getContainingMod().isPresent() || m.getMetadata().getType().equals("builtin") || m.getMetadata().getId().equals("northstar_companion")) continue;
            JsonObject o = new JsonObject();
            o.addProperty("title", m.getMetadata().getName());
            o.addProperty("version", m.getMetadata().getVersion().getFriendlyString());
            o.addProperty("file", m.getOrigin().getKind() == ModOrigin.Kind.PATH && !m.getOrigin().getPaths().isEmpty() ? m.getOrigin().getPaths().get(0).getFileName().toString() : "");
            o.addProperty("enabled", true);
            o.addProperty("kind", "mod");
            out.add(o);
        }
        out.sort((a, b) -> text(a, "title").compareToIgnoreCase(text(b, "title")));
        return out;
    }

    // ---- pictures ----
    private static final Map<String, Identifier> pictures = new HashMap<>();
    /** The picture of a project once it has arrived. The launcher loads it, if the player allows project images. */
    static Identifier picture(String url) {
        if (url.isEmpty() || !online() || !flag(object(state, "services"), "images")) return null;
        if (pictures.containsKey(url)) return pictures.get(url);
        if (pictures.size() > 300) { pictures.values().forEach(i -> { if (i != null) Minecraft.getInstance().getTextureManager().release(i); }); pictures.clear(); }
        pictures.put(url, null);
        int n = pictures.size();
        JsonObject q = op("icon");
        q.addProperty("url", url);
        Link.PICTURES.ask(q).whenComplete((a, e) -> {
            if (e != null || !flag(a, "ok")) return;
            int w = a.get("width").getAsInt(), h = a.get("height").getAsInt();
            byte[] b = Base64.getDecoder().decode(text(a, "rgba"));
            if (w < 1 || h < 1 || w > 256 || h > 256 || b.length != w * h * 4) return;
            NativeImage image = new NativeImage(w, h, false);
            for (int i = 0; i < w * h; i++) image.setPixelABGR(i % w, i / w, (b[i * 4 + 3] & 255) << 24 | (b[i * 4 + 2] & 255) << 16 | (b[i * 4 + 1] & 255) << 8 | b[i * 4] & 255);
            Identifier id = Identifier.fromNamespaceAndPath("northstar_companion", "picture/" + Integer.toHexString(url.hashCode()) + "_" + n);
            Minecraft.getInstance().getTextureManager().register(id, new DynamicTexture(() -> "NorthstarClient project picture", image));
            pictures.put(url, id);
        });
        return null;
    }

    // ---- reading answers ----
    /** Text for the screen. Formatting codes and control characters in names and descriptions are dropped. */
    static String text(JsonObject o, String k) {
        JsonElement e = o == null ? null : o.get(k);
        if (e == null || !e.isJsonPrimitive()) return "";
        String s = e.getAsString();
        StringBuilder b = new StringBuilder(s.length());
        for (int i = 0; i < s.length(); i++) { char c = s.charAt(i); if (c == '\u00a7') i++; else if (!Character.isISOControl(c)) b.append(c); }
        return b.toString();
    }
    static boolean flag(JsonObject o, String k) { return o != null && o.has(k) && o.get(k).isJsonPrimitive() && o.get(k).getAsBoolean(); }
    static long number(JsonObject o, String k) { return o != null && o.has(k) && o.get(k).isJsonPrimitive() ? o.get(k).getAsLong() : 0; }
    static JsonObject object(JsonObject o, String k) { return o != null && o.has(k) && o.get(k).isJsonObject() ? o.getAsJsonObject(k) : null; }
    static JsonArray list(JsonObject o, String k) { return o != null && o.has(k) && o.get(k).isJsonArray() ? o.getAsJsonArray(k) : new JsonArray(); }
    static String size(long b) { return b >= 1 << 20 ? String.format(java.util.Locale.ROOT, "%.1f MB", b / 1048576.0) : Math.max(1, b >> 10) + " KB"; }
    static String count(long n) { return n >= 1_000_000 ? String.format(java.util.Locale.ROOT, "%.1fM", n / 1e6) : n >= 1000 ? n / 1000 + "k" : Long.toString(n); }
}
