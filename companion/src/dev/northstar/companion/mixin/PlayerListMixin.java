package dev.northstar.companion.mixin;

import dev.northstar.companion.Badges;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Names in the player list. */
@Mixin(PlayerTabOverlay.class)
abstract class PlayerListMixin {
    @Inject(method = "getNameForDisplay(Lnet/minecraft/client/multiplayer/PlayerInfo;)Lnet/minecraft/network/chat/Component;", at = @At("RETURN"), cancellable = true)
    private void northstar$badge(PlayerInfo player, CallbackInfoReturnable<Component> info) { info.setReturnValue(Badges.mark(player.getProfile().id(), info.getReturnValue())); }
}