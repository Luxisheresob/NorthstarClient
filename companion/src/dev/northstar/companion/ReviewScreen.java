package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** Every file that a choice adds or removes, before anything is queued. */
final class ReviewScreen extends Screen {
    private final ModScreen parent;
    private final JsonObject question;
    private final boolean install;
    private final Set<String> extra = new LinkedHashSet<>();
    private final List<String> ids = new ArrayList<>();
    private final Set<String> chosen = new LinkedHashSet<>();
    private JsonObject plan;
    private String wrong = "";
    private Rows list;
    private Button go;
    private int request;

    private ReviewScreen(ModScreen parent, boolean install, JsonObject question) { super(Component.literal(install ? "Review download" : "Review removal")); this.parent = parent; this.install = install; this.question = question; }
    static ReviewScreen install(ModScreen parent, List<JsonObject> hits, String version) {
        JsonObject q = Shop.op("check_install");
        q.addProperty("kind", Shop.KINDS[Shop.kind]);
        JsonArray picks = new JsonArray();
        for (JsonObject h : hits) { JsonObject p = new JsonObject(); p.addProperty("title", Shop.text(h, "title")); p.add("project", Shop.text(h, "project").isEmpty() ? JsonNull.INSTANCE : h.get("project")); picks.add(p); }
        q.add("picks", picks);
        if (version != null) q.addProperty("version", version);
        return new ReviewScreen(parent, true, q);
    }
    static ReviewScreen remove(ModScreen parent, List<String> ids) { ReviewScreen r = new ReviewScreen(parent, false, Shop.op("check_remove")); r.ids.addAll(ids); r.chosen.addAll(ids); return r; }

    @Override protected void init() {
        list = addRenderableWidget(new Rows(14, 36, width - 28, height - 36 - 34, title.getString()));
        int w = Math.min(170, (width - 20) / 2);
        addRenderableWidget(Button.builder(Component.literal("Back"), b -> onClose()).bounds(8, height - 22, w, 16).build());
        go = addRenderableWidget(Button.builder(Component.literal(""), b -> queue()).bounds(width - 8 - w, height - 22, w, 16).build());
        if (plan == null) check(); else fill(false);
    }
    private static JsonArray array(Iterable<String> v) { JsonArray a = new JsonArray(); v.forEach(a::add); return a; }
    private void check() {
        plan = null;
        wrong = "";
        if (install) question.add("extra", array(extra)); else question.add("ids", array(ids));
        int mine = ++request;
        fill(true);
        Shop.ask(question, a -> { if (mine == request) { plan = a; fill(true); } }, w -> { if (mine == request) { wrong = w; fill(true); } });
    }
    private void queue() {
        if (plan == null) return;
        JsonObject q = Shop.op("queue");
        q.add("plan", plan.get("plan"));
        go.active = false;
        Shop.ask(q, a -> {
            if (install) { Shop.say(true, "Downloading. Minecraft keeps running as it is."); Shop.started(); }
            else { Shop.removals.clear(); Shop.say(true, "Pending restart. The files stay until Minecraft has closed."); Shop.refresh(); }
            minecraft.gui.setScreen(parent);
        }, w -> { wrong = w; plan = null; fill(true); });
    }

    private static void lines(List<Rows.Row> rows, String head, int color, JsonArray texts) { if (texts.isEmpty()) return; rows.add(Rows.words(head, Rows.STAR, 0)); for (JsonElement e : texts) rows.add(Rows.words(e.getAsString(), color, 6)); }
    private void fill(boolean top) {
        List<Rows.Row> rows = new ArrayList<>();
        boolean ready = false;
        String label = install ? "Download" : "Queue removal";
        if (!wrong.isEmpty()) rows.add(Rows.words(wrong, Rows.BAD, 0));
        else if (plan == null) rows.add(Rows.words(install ? "Checking versions and what they need" : "Checking what needs these files", Rows.SOFT, 0));
        else if (install) {
            lines(rows, "This can't be downloaded", Rows.BAD, Shop.list(plan, "problems"));
            JsonArray items = Shop.list(plan, "install");
            boolean restart = Shop.flag(plan, "restart");
            if (!items.isEmpty()) rows.add(Rows.words(restart ? "Added after a restart" : "Downloaded now, then used at once or after a restart", Rows.STAR, 0));
            for (JsonElement e : items) {
                JsonObject i = e.getAsJsonObject();
                String type = Shop.text(i, "type"), old = Shop.text(i, "replaces");
                rows.add(Rows.words(Shop.text(i, "title") + " " + Shop.text(i, "version") + (type.equals("release") || type.isEmpty() ? "" : " (" + type + ")"), Rows.TEXT, 6));
                rows.add(Rows.words(Shop.text(i, "file") + ", " + Shop.size(Shop.number(i, "size")) + ". " + Shop.text(i, "why") + ".", Rows.DIM, 6));
                if (!old.isEmpty()) rows.add(Rows.words("Replaces version " + old + ", which moves to the profile's backups.", Rows.SKY, 6));
            }
            lines(rows, "Switched on, because something above needs it", Rows.TEXT, Shop.list(plan, "enable"));
            lines(rows, "Already there", Rows.DIM, Shop.list(plan, "satisfied"));
            JsonArray left = Shop.list(plan, "attention");
            if (!left.isEmpty()) rows.add(Rows.words("Left out", Rows.STAR, 0));
            for (JsonElement e : left) rows.add(Rows.words(Shop.text(e.getAsJsonObject(), "title") + ": " + Shop.text(e.getAsJsonObject(), "why"), Rows.BAD, 6));
            JsonArray more = Shop.list(plan, "optional");
            if (!more.isEmpty() || !extra.isEmpty()) rows.add(Rows.words("Optional. Suggested by the authors, not needed.", Rows.STAR, 0));
            for (String id : extra) rows.add(Rows.choice("Included in the list above", "Untick to leave it out", true, () -> { extra.remove(id); check(); }));
            for (JsonElement e : more) { JsonObject o = e.getAsJsonObject(); String id = Shop.text(o, "project"); if (!extra.contains(id)) rows.add(Rows.choice(Shop.text(o, "title"), "Suggested for " + Shop.text(o, "for"), false, () -> { extra.add(id); check(); })); }
            rows.add(Rows.words(restart ? "Minecraft can't load or unload mods while it runs. The files are downloaded and checked now, and put in place when the game restarts. \"Restart now\" does that and brings you back. If it fails, everything is put back." : "Minecraft can load resource packs while it runs. After the download you can choose \"Use now\" in the list of pending changes.", Rows.SOFT, 0));
            if (restart) rows.add(Rows.words("Mods can run any code on your computer. Only take what you trust.", Rows.SOFT, 0));
            ready = Shop.list(plan, "problems").isEmpty() && (!items.isEmpty() || !Shop.list(plan, "enable").isEmpty());
            label = "Download (" + Shop.size(Shop.number(plan, "size")) + ")";
        } else {
            rows.add(Rows.words("Removed after a restart", Rows.STAR, 0));
            for (JsonElement e : Shop.list(plan, "remove")) { JsonObject i = e.getAsJsonObject(); rows.add(Rows.words(Shop.text(i, "title") + " " + Shop.text(i, "version"), Rows.TEXT, 6)); rows.add(Rows.words(Shop.text(i, "file") + " moves to the profile's backups.", Rows.DIM, 6)); }
            lines(rows, "Please check", Rows.BAD, Shop.list(plan, "warnings"));
            JsonArray unused = Shop.list(plan, "unused");
            if (!unused.isEmpty()) rows.add(Rows.words("Nothing else needs these any more", Rows.STAR, 0));
            for (JsonElement e : unused) { JsonObject o = e.getAsJsonObject(); rows.add(Rows.choice("Also remove " + Shop.text(o, "title"), Shop.text(o, "file"), false, () -> { ids.add(Shop.text(o, "id")); check(); })); }
            rows.add(Rows.words("Minecraft has these files open, so they stay until the game has closed. Settings and worlds are not touched. You can cancel this in the list of pending changes.", Rows.SOFT, 0));
            ready = true;
            label = "Queue removal (" + Shop.list(plan, "remove").size() + ")";
        }
        list.set(rows, 1, top);
        go.setMessage(Component.literal(label));
        go.active = ready && Shop.online();
    }
    @Override public void tick() { Shop.tick(); }
    @Override public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        Night.sky(g, width, height);
        ModScreen.panel(g, 4, 4, width - 4, height - 28);
        super.extractRenderState(g, mouseX, mouseY, delta);
        ModScreen.write(g, font, title.getString(), 30, 10, Rows.TEXT, width - 14);
        Night.star(g, 18, 18);
        JsonObject p = Shop.object(Shop.state, "profile");
        if (p != null) ModScreen.write(g, font, "For " + Shop.text(p, "name") + ", " + Shop.text(p, "loader") + ", Minecraft " + Shop.text(p, "game"), 30, 21, Rows.DIM, width - 14);
    }
    @Override public void onClose() { minecraft.gui.setScreen(parent); }
    @Override public boolean isPauseScreen() { return parent.isPauseScreen(); }
}
