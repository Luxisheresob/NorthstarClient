package dev.northstar.companion.mixin;

import dev.northstar.companion.ModScreen;
import net.minecraft.client.gui.screens.PauseScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Adds one button to the pause menu. */
@Mixin(PauseScreen.class)
abstract class PauseScreenMixin extends Screen {
    private PauseScreenMixin(Component title) { super(title); }

    @Inject(method = "init()V", at = @At("TAIL"))
    private void northstar$button(CallbackInfo info) {
        if (ModScreen.offered() && ((PauseScreen) (Object) this).showsPauseMenu()) addRenderableWidget(ModScreen.opener(this));
    }
}
