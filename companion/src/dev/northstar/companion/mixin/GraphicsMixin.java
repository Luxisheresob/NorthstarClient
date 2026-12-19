package dev.northstar.companion.mixin;

import com.mojang.renderpearl.api.pipeline.RenderPipeline;
import dev.northstar.companion.Cosmos;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Gives Minecraft's buttons and sliders another background while the menus show the night sky. */
@Mixin(GuiGraphicsExtractor.class)
abstract class GraphicsMixin {
    @Inject(method = "blitSprite(Lcom/mojang/renderpearl/api/pipeline/RenderPipeline;Lnet/minecraft/resources/Identifier;IIIII)V", at = @At("HEAD"), cancellable = true)
    private void northstar$cosmos(RenderPipeline pipeline, Identifier sprite, int x, int y, int w, int h, int color, CallbackInfo info) {
        if (Cosmos.draw((GuiGraphicsExtractor) (Object) this, sprite, x, y, w, h, color)) info.cancel();
    }
}