package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.net.URI;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.ConfirmLinkScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** One project: what it is, what it needs, and its versions. */
final class DetailScreen extends Screen implements Night.Look {
    private final ModScreen parent;
    private final JsonObject hit;
    private JsonObject info;
    private String wrong = "";
    private Rows list;
    private Button page;
    private int left, wide;

    DetailScreen(ModScreen parent, JsonObject hit) { super(Component.literal(Shop.text(hit, "title"))); this.parent = parent; this.hit = hit; }

    @Override protected void init() {
        wide = Math.min(ModScreen.WIDTH, width - 16);
        left = (width - wide) / 2;
        list = addRenderableWidget(new Rows(left, 48, wide, height - 48 - 32, "About " + Shop.text(hit, "title")));
        addRenderableWidget(Button.builder(Component.literal("Back"), b -> onClose()).bounds(left, height - 25, 70, 18).build());
        page = addRenderableWidget(Button.builder(Component.literal("Open on Modrinth"), b -> open()).bounds(left + wide - 110, height - 25, 110, 18).build());
        if (info == null) {
            JsonObject q = Shop.op("details");
            q.addProperty("kind", Shop.KINDS[Shop.kind]);
            q.addProperty("project", Shop.text(hit, "project"));
            Shop.ask(q, a -> { info = a; fill(); }, w -> { wrong = w; fill(); });
        }
        fill();
    }
    private void open() {
        String u = Shop.text(info, "page");
        if (u.startsWith("https://modrinth.com/")) ConfirmLinkScreen.confirmLinkNow(this, URI.create(u));
    }

    private void fill() {
        List<Rows.Row> rows = new ArrayList<>();
        if (!wrong.isEmpty()) rows.add(Rows.words(wrong, Rows.BAD, 0));
        else if (info == null) rows.add(Rows.words("Loading", Rows.SOFT, 0));
        else {
            rows.add(Rows.words(Shop.text(info, "text"), Rows.TEXT, 0));
            List<String> needs = new ArrayList<>();
            for (JsonElement e : Shop.list(info, "depends")) {
                JsonObject d = e.getAsJsonObject();
                if (Shop.text(d, "kind").equals("Needs")) needs.add(Shop.text(d, "title"));
                else if (Shop.text(d, "kind").startsWith("Does")) rows.add(Rows.words("Does not run with " + Shop.text(d, "title"), Rows.BAD, 0));
            }
            if (!needs.isEmpty()) rows.add(Rows.words("Also installs " + String.join(", ", needs) + ", if missing", Rows.SOFT, 0));
            if (Shop.kind == 0) rows.add(Rows.words("Mods can run any code on your computer. Only install what you trust.", Rows.DIM, 0));
            JsonArray versions = Shop.list(info, "versions");
            rows.add(Rows.words(versions.isEmpty() ? "No version fits " + Shop.text(info, "fit") : "Versions", versions.isEmpty() ? Rows.BAD : Rows.STAR, 0));
            for (JsonElement e : versions) rows.add(version(e.getAsJsonObject()));
        }
        list.set(rows, 1, true);
        page.active = !Shop.text(info, "page").isEmpty();
    }
    private Rows.Row version(JsonObject v) {
        boolean added = false;
        for (JsonElement e : Shop.pending("add")) added |= Shop.text(e.getAsJsonObject(), "project").equals(Shop.text(info, "project")) && Shop.text(e.getAsJsonObject(), "version").equals(Shop.text(v, "number"));
        boolean have = added || Shop.flag(v, "installed");
        String state = added ? "Added" : "Installed";
        String type = Shop.text(v, "type");
        return new Rows.Row() {
            @Override int height(Font f, int w) { return 22; }
            @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) {
                Night.card(g, x, y, w, 22, false, over);
                int r = x + w - 4 - ModScreen.BUTTON, end = ModScreen.write(g, f, Shop.text(v, "number"), x + 7, y + 7, Rows.TEXT, r - 6);
                if (!type.equals("release")) end = ModScreen.write(g, f, type, end + 6, y + 7, Rows.STAR, r - 6);
                ModScreen.write(g, f, Shop.text(v, "date"), end + 6, y + 7, Rows.DIM, r - 6);
                if (have) g.centeredText(f, state, r + ModScreen.BUTTON / 2, y + 7, Rows.GOOD);
                else if (Shop.online()) Night.button(g, f, "Install", r, y + 3, ModScreen.BUTTON, 16, Shop.flag(v, "best"), over && mx >= r);
            }
            @Override void click(int x, int y, int w) { if (x >= w - 4 - ModScreen.BUTTON) tick(); }
            @Override void activate() { tick(); }
            @Override void tick() { if (have || !Shop.online()) return; minecraft.gui.setScreen(parent); Shop.install(hit, Shop.text(v, "id")); }
            @Override String narration() { return "Version " + Shop.text(v, "number") + ", " + type + (have ? ", " + state : ""); }
        };
    }
    @Override public void tick() { Shop.tick(); }
    @Override public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        Night.sky(g, width, height);
        super.extractRenderState(g, mouseX, mouseY, delta);
        Night.picture(g, font, left, 8, 32, Shop.text(info, "icon").isEmpty() ? Shop.text(hit, "icon") : Shop.text(info, "icon"), Shop.text(hit, "title"));
        ModScreen.write(g, font, Shop.text(hit, "title"), left + 40, 14, Rows.TEXT, left + wide);
        String by = Shop.text(info, "author").isEmpty() ? Shop.text(hit, "author") : Shop.text(info, "author");
        ModScreen.write(g, font, (by.isEmpty() ? "" : "by " + by + ", ") + (info == null ? "" : Shop.count(Shop.number(info, "downloads")) + " downloads"), left + 40, 26, Rows.DIM, left + wide);
    }
    @Override public void onClose() { minecraft.gui.setScreen(parent); }
    @Override public boolean isPauseScreen() { return parent.isPauseScreen(); }
}