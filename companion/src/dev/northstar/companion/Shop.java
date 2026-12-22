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

    // What the player chose and typed.
    static int kind;
    static String words = "";

    /** Something to install. @param version one exact version, or null for the newest that fits */
    private record Wish(JsonObject hit, int kind, String version) { }
    /** What was pressed while something else is downloading. One after the other. */
    private static final Map<String, Wish> line = new LinkedHashMap<>();
    /** What is being looked up or downloaded now, by its key. */
    private static String active;

    private Shop() { }

    static boolean online() { return state != null; }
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
            if (state != null) { job(); step(); } else { active = null; line.clear(); }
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
        active = null;
        switch (s) {
            case "done" -> { }
            case "cancelled" -> say(true, "Stopped. Nothing was added.");
            default -> say(false, text(j, "error"));
        }
    }
    private static boolean started;

    // ---- installing and removing ----
    static void install(JsonObject hit, String version) { line.putIfAbsent(key(hit), new Wish(hit, kind, version)); step(); }
    static void forget() { line.clear(); }
    /** What the button of a project says. */
    static String progress(String key) { return key.equals(active) ? (int) (100 * fraction()) + "%" : line.containsKey(key) ? "Waiting" : "Install"; }
    static double fraction() { JsonObject j = object(state, "job"); return busy() && j.has("fraction") && j.get("fraction").isJsonPrimitive() ? Math.max(0, Math.min(1, j.get("fraction").getAsDouble())) : 0; }
    private static void step() {
        if (active != null || line.isEmpty() || !online() || busy()) return;
        String key = line.keySet().iterator().next(), title;
        Wish w = line.remove(key);
        active = key;
        title = text(w.hit, "title");
        JsonObject q = op("check_install"), pick = new JsonObject();
        q.addProperty("kind", KINDS[w.kind]);
        pick.addProperty("title", title);
        pick.add("project", w.hit.get("project"));
        JsonArray picks = new JsonArray();
        picks.add(pick);
        q.add("picks", picks);
        if (w.version != null) q.addProperty("version", w.version);
        ask(q, plan -> {
            // Only what was pressed, and what it needs: that can start. Anything else is shown first.
            boolean plain = list(plan, "problems").isEmpty() && list(plan, "attention").isEmpty() && list(plan, "enable").isEmpty() && !list(plan, "install").isEmpty();
            List<String> also = new ArrayList<>();
            for (JsonElement e : list(plan, "install")) { JsonObject i = e.getAsJsonObject(); plain &= text(i, "replaces").isEmpty(); if (!text(i, "title").equals(title)) also.add(text(i, "title")); }
            if (plain) { if (!also.isEmpty()) say(true, title + " needs " + String.join(", ", also) + ", so that is installed too."); start(key, plan); return; }
            active = null;
            review(true, title, plan, () -> { active = key; start(key, plan); });
        }, e -> { active = null; say(false, e); });
    }
    private static void start(String key, JsonObject plan) {
        JsonObject q = op("queue");
        q.add("plan", plan.get("plan"));
        ask(q, a -> { started = true; refresh(); }, e -> { if (key.equals(active)) active = null; say(false, e); });
    }
    private static void review(boolean install, String title, JsonObject plan, Runnable go) {
        Minecraft mc = Minecraft.getInstance();
        if (mc.gui.screen() instanceof Night.Look && !(mc.gui.screen() instanceof ReviewScreen)) Minecraft.getInstance().gui.setScreen(new ReviewScreen(mc.gui.screen(), install, title, plan, go));
        else say(false, title + " was not " + (install ? "installed" : "removed") + ", because it changes more than that. Press its button again to see what.");
    }
    static void remove(JsonObject item) {
        JsonObject q = op("check_remove");
        q.add("ids", ids(item));
        ask(q, plan -> {
            Runnable go = () -> { JsonObject o = op("queue"); o.add("plan", plan.get("plan")); ask(o, a -> refresh()); };
            if (list(plan, "warnings").isEmpty()) go.run(); else review(false, text(item, "title"), plan, go);
        });
    }
    static void undo(JsonObject item) { JsonObject q = op("cancel"); q.add("ids", ids(item)); ask(q, a -> refresh()); }
    private static JsonArray ids(JsonObject item) { JsonArray a = new JsonArray(); a.add(text(item, "id")); return a; }

    static boolean busy() { JsonObject j = object(state, "job"); return j != null && text(j, "status").equals("running"); }

    static JsonArray pending(String part) { JsonObject p = object(state, "pending"); return p == null ? new JsonArray() : list(p, part); }
    /** Changes that need a restart. A pack that can be used at once does not. */
    static int waitingCount() { int n = pending("remove").size() + pending("enable").size(); for (JsonElement e : pending("add")) if (!flag(e.getAsJsonObject(), "now")) n++; return n; }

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
            Pictures.keep(id, image, false);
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
