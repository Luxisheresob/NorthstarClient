package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** Shown only when a choice does more than add or remove what was pressed, or can't be done. */
final class ReviewScreen extends Screen implements Night.Look {
    private final Screen parent;
    private final JsonObject plan;
    private final boolean install;
    private final Runnable go;

    ReviewScreen(Screen parent, boolean install, String title, JsonObject plan, Runnable go) { super(Component.literal((install ? "Install " : "Remove ") + title + "?")); this.parent = parent; this.install = install; this.plan = plan; this.go = go; }

    @Override protected void init() {
        int w = Math.min(420, width - 28), x = (width - w) / 2, b = Math.min(120, (w - 6) / 2);
        Rows list = addRenderableWidget(new Rows(x, 32, w, height - 32 - 34, title.getString()));
        List<Rows.Row> rows = new ArrayList<>();
        if (install) {
            for (JsonElement e : Shop.list(plan, "problems")) rows.add(Rows.words(e.getAsString(), Rows.BAD, 0));
            for (JsonElement e : Shop.list(plan, "attention")) rows.add(Rows.words(Shop.text(e.getAsJsonObject(), "title") + ": " + Shop.text(e.getAsJsonObject(), "why"), Rows.BAD, 0));
            for (JsonElement e : Shop.list(plan, "install")) {
                JsonObject i = e.getAsJsonObject();
                String old = Shop.text(i, "replaces"), name = Shop.text(i, "title") + " " + Shop.text(i, "version");
                rows.add(Rows.words(old.isEmpty() ? "Adds " + name + "." : name + " replaces version " + old + ". The old file is kept in the profile's backups.", Rows.TEXT, 0));
            }
            for (JsonElement e : Shop.list(plan, "enable")) rows.add(Rows.words("Switches on " + e.getAsString() + ", because it is needed.", Rows.TEXT, 0));
        } else {
            for (JsonElement e : Shop.list(plan, "warnings")) rows.add(Rows.words(e.getAsString(), Rows.BAD, 0));
            rows.add(Rows.words("The file is kept in the profile's backups.", Rows.SOFT, 0));
        }
        list.set(rows, 1, true);
        addRenderableWidget(Button.builder(Component.literal("Cancel"), k -> onClose()).bounds(x, height - 26, b, 18).build());
        Button yes = addRenderableWidget(Button.builder(Component.literal(install ? "Install" : "Remove"), k -> { onClose(); go.run(); }).bounds(x + w - b, height - 26, b, 18).build());
        yes.active = Shop.list(plan, "problems").isEmpty() && (!install || Shop.list(plan, "install").size() + Shop.list(plan, "enable").size() > 0);
    }
    @Override public void tick() { Shop.tick(); }
    @Override public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        Night.sky(g, width, height);
        super.extractRenderState(g, mouseX, mouseY, delta);
        int w = Math.min(420, width - 28);
        ModScreen.write(g, font, title.getString(), (width - w) / 2, 14, Rows.TEXT, (width + w) / 2);
    }
    @Override public void onClose() { minecraft.gui.setScreen(parent); }
    @Override public boolean isPauseScreen() { return parent.isPauseScreen(); }
}