package dev.northstar.companion.mixin;

import dev.northstar.companion.Land;
import dev.northstar.companion.Stars;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.options.OptionsScreen;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Adds the switches to the options, where they are found with any video settings mod. */
@Mixin(OptionsScreen.class)
abstract class OptionsScreenMixin extends Screen {
    private OptionsScreenMixin(Component title) { super(title); }

    @Inject(method = "init()V", at = @At("TAIL"))
    private void northstar$button(CallbackInfo info) { addRenderableWidget(Stars.button(this)); addRenderableWidget(Land.button()); }
}
