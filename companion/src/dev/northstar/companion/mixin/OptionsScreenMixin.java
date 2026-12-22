package dev.northstar.companion.mixin;

import dev.northstar.companion.Land;
import dev.northstar.companion.Stars;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.options.OptionsScreen;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Adds the switches to the options, where they are found with any video settings mod. */
@Mixin(OptionsScreen.class)
abstract class OptionsScreenMixin extends Screen {
    private OptionsScreenMixin(Component title) { super(title); }

    @Unique private Button northstar$stars, northstar$land;

    @Inject(method = "init()V", at = @At("TAIL"))
    private void northstar$button(CallbackInfo info) {
        northstar$stars = addRenderableWidget(Stars.button());
        northstar$land = addRenderableWidget(Land.button());
        northstar$place(info);
    }
    /** A row of their own in the free space below the first one. If there is none, they go into the corners. */
    @Inject(method = "repositionElements()V", at = @At("TAIL"))
    private void northstar$place(CallbackInfo info) {
        if (northstar$stars == null) return;
        int first = Integer.MAX_VALUE, next = Integer.MAX_VALUE, left = width;
        for (GuiEventListener c : children()) if (c instanceof AbstractWidget w && w != northstar$stars && w != northstar$land && w.getWidth() == 150) first = Math.min(first, w.getY());
        for (GuiEventListener c : children()) if (c instanceof AbstractWidget w && w != northstar$stars && w != northstar$land && w.getWidth() == 150) { if (w.getY() > first) next = Math.min(next, w.getY()); else left = Math.min(left, w.getX()); }
        boolean row = next != Integer.MAX_VALUE && next - first >= 20 + 20 + 8;
        int y = row ? (first + next) / 2 : 6;
        northstar$stars.setPosition(row ? left : 6, y);
        northstar$land.setPosition(row ? left + 158 : width - 156, y);
    }
}
