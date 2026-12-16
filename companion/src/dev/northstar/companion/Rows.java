package dev.northstar.companion;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.narration.NarratedElementType;
import net.minecraft.client.gui.narration.NarrationElementOutput;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.util.FormattedCharSequence;

/** A scrolling list or grid that works with mouse, keyboard and narrator. */
final class Rows extends AbstractWidget {
    static final int TEXT = 0xFFFFFFFF, SOFT = 0xFFB8BCC8, DIM = 0xFF8A8F9E, STAR = 0xFFFFD27A, GOOD = 0xFF8FE39B, BAD = 0xFFFF8F8F, SKY = 0xFF9CC4FF;

    abstract static class Row {
        abstract int height(Font font, int width);
        abstract void draw(GuiGraphicsExtractor g, Font font, int x, int y, int w, int mouseX, int mouseY, boolean hovered);
        /** Position inside the row. */
        void click(int x, int y, int w) { activate(); }
        void activate() { }
        void tick() { }
        boolean selectable() { return true; }
        abstract String narration();
    }

    private List<Row> rows = List.of();
    private int columns = 1, scroll, chosen = -1;
    private boolean dragging;

    Rows(int x, int y, int w, int h, String name) { super(x, y, w, h, Component.literal(name)); }

    void set(List<Row> rows, int columns, boolean top) { this.rows = rows; this.columns = Math.max(1, columns); if (top) { scroll = 0; chosen = -1; } chosen = Math.min(chosen, rows.size() - 1); clamp(); }
    int scroll() { return scroll; }
    void scroll(int s) { scroll = s; clamp(); }

    private int cell() { return (width - 5 - (columns - 1) * 4) / columns; }
    private int line(int first) { Font f = Minecraft.getInstance().font; int h = 0; for (int i = first; i < Math.min(rows.size(), first + columns); i++) h = Math.max(h, rows.get(i).height(f, cell())); return h + 3; }
    private int total() { int t = 0; for (int i = 0; i < rows.size(); i += columns) t += line(i); return t; }
    private void clamp() { scroll = Math.max(0, Math.min(scroll, total() - height)); }

    @Override protected void extractWidgetRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float delta) {
        Font font = Minecraft.getInstance().font;
        g.enableScissor(getX(), getY(), getRight(), getBottom());
        int y = getY() - scroll, w = cell();
        boolean inside = isMouseOver(mouseX, mouseY);
        for (int i = 0; i < rows.size(); i += columns) {
            int h = line(i);
            if (y + h > getY() && y < getBottom()) for (int c = 0; c < columns && i + c < rows.size(); c++) {
                Row r = rows.get(i + c);
                int x = getX() + c * (w + 4);
                boolean over = inside && mouseX >= x && mouseX < x + w && mouseY >= y && mouseY < y + h - 3;
                r.draw(g, font, x, y, w, mouseX, mouseY, over);
                if (isFocused() && chosen == i + c) g.outline(x, y, w, h - 3, TEXT);
            }
            y += h;
        }
        g.disableScissor();
        int t = total();
        if (t > height) { int size = Math.max(12, height * height / t), top = getY() + (height - size) * scroll / (t - height); g.fill(getRight() - 3, getY(), getRight(), getBottom(), 0x60000000); g.fill(getRight() - 3, top, getRight(), top + size, dragging ? TEXT : DIM); }
    }

    private int at(double mx, double my) {
        int y = getY() - scroll, w = cell();
        for (int i = 0; i < rows.size(); i += columns) { int h = line(i); if (my >= y && my < y + h - 3) { int c = (int) ((mx - getX()) / (w + 4)); return c < columns && i + c < rows.size() && mx < getX() + c * (w + 4) + w ? i + c : -1; } y += h; }
        return -1;
    }
    private int top(int index) { int y = 0; for (int i = 0; i + columns <= index; i += columns) y += line(i); return y; }

    @Override public boolean mouseClicked(MouseButtonEvent e, boolean twice) {
        if (!active || !visible || !isMouseOver(e.x(), e.y()) || e.button() != InputConstants.MOUSE_BUTTON_LEFT) return false;
        if (e.x() >= getRight() - 4 && total() > height) { dragging = true; return true; }
        int i = at(e.x(), e.y());
        if (i < 0 || !rows.get(i).selectable()) return true;
        chosen = i;
        playDownSound(Minecraft.getInstance().getSoundManager());
        rows.get(i).click((int) (e.x() - getX()) - i % columns * (cell() + 4), (int) (e.y() - getY()) + scroll - top(i - i % columns), cell());
        return true;
    }
    @Override public boolean mouseDragged(MouseButtonEvent e, double dx, double dy) {
        if (!dragging) return false;
        int t = total(), size = Math.max(12, height * height / t);
        scroll = (int) ((e.y() - getY() - size / 2.0) * (t - height) / Math.max(1, height - size));
        clamp();
        return true;
    }
    @Override public boolean mouseReleased(MouseButtonEvent e) { boolean was = dragging; dragging = false; return was; }
    @Override public boolean mouseScrolled(double x, double y, double sideways, double up) { if (!isMouseOver(x, y)) return false; scroll -= (int) (up * 24); clamp(); return true; }

    private void move(int by) {
        int i = chosen < 0 ? (by > 0 ? -by : 0) : chosen;
        do i += by; while (i >= 0 && i < rows.size() && !rows.get(i).selectable());
        if (i < 0 || i >= rows.size()) { scroll += by * 12; clamp(); return; }
        chosen = i;
        int y = top(i - i % columns), h = line(i - i % columns);
        if (y < scroll) scroll = y; else if (y + h > scroll + height) scroll = y + h - height;
        clamp();
    }
    @Override public boolean keyPressed(KeyEvent e) {
        if (!isFocused()) return false;
        if (e.isDown()) move(columns);
        else if (e.isUp()) move(-columns);
        else if (e.isRight() && columns > 1) move(1);
        else if (e.isLeft() && columns > 1) move(-1);
        else if (e.key() == InputConstants.KEY_PAGEDOWN || e.key() == InputConstants.KEY_PAGEUP) { scroll += (e.key() == InputConstants.KEY_PAGEDOWN ? 1 : -1) * (height - 20); clamp(); }
        else if (chosen < 0) return false;
        else if (e.key() == InputConstants.KEY_SPACE) rows.get(chosen).tick();
        else if (e.isConfirmation()) rows.get(chosen).activate();
        else return false;
        return true;
    }
    @Override protected void updateWidgetNarration(NarrationElementOutput out) {
        out.add(NarratedElementType.TITLE, getMessage());
        if (chosen >= 0 && chosen < rows.size()) out.add(NarratedElementType.POSITION, rows.get(chosen).narration());
        out.add(NarratedElementType.USAGE, "Arrow keys choose, space ticks, enter opens.");
    }

    // ---- ready-made rows ----
    static String fit(Font f, String s, int w) { return f.width(s) <= w ? s : f.plainSubstrByWidth(s, Math.max(0, w - f.width("…"))).stripTrailing() + "…"; }
    static void checkbox(GuiGraphicsExtractor g, int x, int y, boolean on, boolean hovered) {
        g.fill(x, y, x + 10, y + 10, 0xFF101218);
        g.outline(x, y, 10, 10, on ? STAR : hovered ? TEXT : DIM);
        if (on) g.fill(x + 3, y + 3, x + 7, y + 7, STAR);
    }

    /** A paragraph that wraps. */
    static Row words(String text, int color, int indent) {
        return new Row() {
            private List<FormattedCharSequence> lines = List.of();
            private int known = -1;
            private List<FormattedCharSequence> lines(Font f, int w) { if (known != w) { known = w; lines = f.split(Component.literal(text), Math.max(20, w - indent - 2)); } return lines; }
            @Override int height(Font f, int w) { return Math.max(1, lines(f, w).size()) * 10; }
            @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) { int at = y; for (FormattedCharSequence l : lines(f, w)) { g.text(f, l, x + indent, at, color); at += 10; } }
            @Override boolean selectable() { return false; }
            @Override String narration() { return text; }
        };
    }
    /** A line with a checkbox. */
    static Row choice(String text, String about, boolean on, Runnable change) {
        return new Row() {
            @Override int height(Font f, int w) { return about.isEmpty() ? 13 : 23; }
            @Override void draw(GuiGraphicsExtractor g, Font f, int x, int y, int w, int mx, int my, boolean over) { if (over) g.fill(x, y, x + w, y + height(f, w), 0x30FFFFFF); checkbox(g, x + 2, y + 1, on, over); g.text(f, fit(f, text, w - 18), x + 16, y + 2, TEXT); if (!about.isEmpty()) g.text(f, fit(f, about, w - 18), x + 16, y + 12, DIM); }
            @Override void activate() { change.run(); }
            @Override void tick() { change.run(); }
            @Override String narration() { return text + (on ? ", ticked" : ", not ticked"); }
        };
    }
}
