package dev.northstar.companion.mixin;

import dev.northstar.companion.ModScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Adds one button to the title screen. */
@Mixin(TitleScreen.class)
abstract class TitleScreenMixin extends Screen {
    private TitleScreenMixin(Component title) { super(title); }

    @Inject(method = "init()V", at = @At("TAIL"))
    private void northstar$button(CallbackInfo info) { addRenderableWidget(ModScreen.opener(this)); }
}
