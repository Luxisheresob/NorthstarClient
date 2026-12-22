package dev.northstar.companion.mixin;

import dev.northstar.companion.Backdrop;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Draws another picture where the menus show Minecraft's panorama. Screens inside a world don't have one. */
@Mixin(Screen.class)
abstract class ScreenMixin {
    @Inject(method = "extractPanorama(Lnet/minecraft/client/gui/GuiGraphicsExtractor;F)V", at = @At("HEAD"), cancellable = true)
    private void northstar$backdrop(GuiGraphicsExtractor g, float delta, CallbackInfo info) {
        Screen s = (Screen) (Object) this;
        if (Backdrop.draw(g, s.width, s.height, s instanceof TitleScreen)) info.cancel();
    }
}