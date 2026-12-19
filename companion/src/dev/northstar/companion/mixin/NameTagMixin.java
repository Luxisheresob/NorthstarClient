package dev.northstar.companion.mixin;

import dev.northstar.companion.Badges;
import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Names above players. Where Minecraft shows none, for example for someone invisible, there is no badge either. */
@Mixin(EntityRenderer.class)
abstract class NameTagMixin {
    // In two parts, because tools/companion.ps1 renames the first one in other places.
    @Inject(method = "extractRenderState" + "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/entity/state/EntityRenderState;F)V", at = @At("TAIL"))
    private void northstar$badge(Entity entity, EntityRenderState state, float delta, CallbackInfo info) {
        if (state.nameTag != null && entity instanceof Player) state.nameTag = Badges.mark(entity.getUUID(), state.nameTag);
    }
}