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
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;

/** One project: what it is, what it needs, and which version to take. */
final class DetailScreen extends Screen {
    private final ModScreen parent;
    private final JsonObject hit;
    private JsonObject info;
    private String wrong = "", version = "";
    private Rows list;
    private Button take, page;

    DetailScreen(ModScreen parent, JsonObject hit) { super(Component.literal(Shop.text(hit, "title"))); this.parent = parent; this.hit = hit; }

    @Override protected void init() {
        list = addRenderableWidget(new Rows(14, 52, width - 28, height - 52 - 34, "About " + Shop.text(hit, "title")));
        int w = Math.min(150, (width - 24) / 3);
        addRenderableWidget(Button.builder(Component.literal("Back"), b -> onClose()).bounds(8, height - 22, w, 16).build());
        page = addRenderableWidget(Button.builder(Component.literal("Open Modrinth page"), b -> open()).bounds(12 + w, height - 22, w, 16).build());
        take = addRenderableWidget(Button.builder(Component.literal("Review download"), b -> minecraft.gui.setScreen(ReviewScreen.install(parent, List.of(hit), version))).bounds(width - 8 - w, height - 22, w, 16).build());
        if (info == null) {
            JsonObject q = Shop.op("details");
            q.addProperty("kind", Shop.KINDS[Shop.kind]);
            q.addProperty("project", Shop.text(hit, "project"));
            Shop.ask(q, a -> { info = a; for (JsonElement e : Shop.list(a, "versions")) if (Shop.flag(e.getAsJsonObject(), "best")) version = Shop.text(e.getAsJsonObject(), "id"); fill(true); }, w2 -> { wrong = w2; fill(true); });
        }
        fill(true);
    }
    private void open() {
        String u = Shop.text(info, "page");
        if (u.startsWith("https://modrinth.com/")) ConfirmLinkScreen.confirmLinkNow(this, URI.create(u));
    }

    private void fill(boolean top) {
        List<Rows.Row> rows = new ArrayList<>();
        if (!wrong.isEmpty()) rows.add(Rows.words(wrong, Rows.BAD, 0));
        else if (info == null) rows.add(Rows.words("Loading", Rows.SOFT, 0));
        else {
            rows.add(Rows.words(Shop.text(info, "text"), Rows.TEXT, 0));
            String license = Shop.text(info, "license");
            rows.add(Rows.words(Shop.text(info, "side") + ". " + Shop.count(Shop.number(info, "downloads")) + " downloads. Licence: " + (license.isEmpty() ? "not stated" : license) + ".", Rows.DIM, 0));
            String have = Shop.text(info, "installed");
            if (!have.isEmpty()) rows.add(Rows.words("Installed: " + have + ". Another version replaces it after a restart.", Rows.STAR, 0));
            JsonArray needs = Shop.list(info, "depends");
            for (JsonElement e : needs) { JsonObject d = e.getAsJsonObject(); String k = Shop.text(d, "kind"); rows.add(Rows.words(k + " " + Shop.text(d, "title"), k.startsWith("Does") ? Rows.BAD : Rows.SOFT, 0)); }
            JsonArray versions = Shop.list(info, "versions");
            rows.add(Rows.words(versions.isEmpty() ? "There is no version for " + Shop.text(info, "fit") + "." : "Versions for " + Shop.text(info, "fit"), versions.isEmpty() ? Rows.BAD : Rows.STAR, 0));
            for (JsonElement e : versions) {
                JsonObject v = e.getAsJsonObject();
                String id = Shop.text(v, "id"), type = Shop.text(v, "type");
                rows.add(new Rows.Row() {
                    @Override int height(Font f, int w) { return 14; }
                    @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) {
                        boolean on = id.equals(version);
                        g.fill(x, y, x + w, y + 14, on ? 0xC0343A4C : over ? 0xA0262A36 : 0x80161922);
                        if (on) g.fill(x, y, x + 2, y + 14, Rows.STAR);
                        int right = x + w - 4, end = ModScreen.write(g, f, Shop.text(v, "number"), x + 6, y + 3, Rows.TEXT, right);
                        if (!type.equals("release")) end = ModScreen.write(g, f, type, end + 6, y + 3, Rows.STAR, right);
                        if (Shop.flag(v, "installed")) end = ModScreen.write(g, f, "installed", end + 6, y + 3, Rows.GOOD, right);
                        else if (Shop.flag(v, "best")) end = ModScreen.write(g, f, "recommended", end + 6, y + 3, Rows.GOOD, right);
                        String about = Shop.text(v, "date") + ", " + Shop.size(Shop.number(v, "size"));
                        if (right - f.width(about) > end + 6) g.text(f, about, right - f.width(about), y + 3, Rows.DIM);
                    }
                    @Override void activate() { version = id; }
                    @Override void tick() { version = id; }
                    @Override String narration() { return "Version " + Shop.text(v, "number") + ", " + type + (id.equals(version) ? ", chosen" : ""); }
                });
            }
        }
        list.set(rows, 1, top);
        boolean chosen = false;
        for (JsonElement e : Shop.list(info, "versions")) chosen |= Shop.text(e.getAsJsonObject(), "id").equals(version);
        take.active = chosen && Shop.online();
        page.active = !Shop.text(info, "page").isEmpty();
    }
    @Override public void tick() { Shop.tick(); if (take.active && (!Shop.online() || Shop.busy())) take.active = false; }
    @Override public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        ModScreen.panel(g, 4, 4, width - 4, height - 28);
        super.extractRenderState(g, mouseX, mouseY, delta);
        String url = Shop.text(info, "icon").isEmpty() ? Shop.text(hit, "icon") : Shop.text(info, "icon");
        Identifier p = Shop.picture(url);
        if (p != null) g.blit(RenderPipelines.GUI_TEXTURED, p, 10, 10, 0, 0, 32, 32, 32, 32); else g.fill(10, 10, 42, 42, 0xFF2A3040);
        ModScreen.write(g, font, Shop.text(hit, "title"), 48, 12, Rows.TEXT, width - 10);
        String by = Shop.text(info, "author");
        ModScreen.write(g, font, (by.isEmpty() ? "" : "by " + by + ", ") + "from Modrinth", 48, 23, Rows.DIM, width - 10);
        if (info != null) ModScreen.write(g, font, Shop.text(info, "fit"), 48, 34, Rows.GOOD, width - 10);
    }
    @Override public void onClose() { minecraft.gui.setScreen(parent); }
    @Override public boolean isPauseScreen() { return parent.isPauseScreen(); }
}
