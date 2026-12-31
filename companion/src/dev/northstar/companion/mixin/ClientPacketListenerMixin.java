package dev.northstar.companion.mixin;

import dev.northstar.companion.Land;
import dev.northstar.companion.Practice;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.game.ClientboundEntityEventPacket;
import net.minecraft.network.protocol.game.ClientboundExplodePacket;
import net.minecraft.network.protocol.game.ClientboundForgetLevelChunkPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** The server tells the game to forget land. With "Keep visited land" it stays in view. */
@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin {
    @Inject(method = "handleForgetLevelChunk(Lnet/minecraft/network/protocol/game/ClientboundForgetLevelChunkPacket;)V", at = @At("HEAD"), cancellable = true)
    private void northstar$keep(ClientboundForgetLevelChunkPacket packet, CallbackInfo info) { if (Land.keep(packet.pos())) info.cancel(); }

    /** Shows whether a cart, crystal or anchor of the player went off. */
    @Inject(method = "handleExplosion(Lnet/minecraft/network/protocol/game/ClientboundExplodePacket;)V", at = @At("TAIL"))
    private void northstar$explosion(ClientboundExplodePacket packet, CallbackInfo info) { Practice.explosion(packet.center()); }

    /** 35 is a totem that saved somebody. Only the player's own counts. */
    @Inject(method = "handleEntityEvent(Lnet/minecraft/network/protocol/game/ClientboundEntityEventPacket;)V", at = @At("TAIL"))
    private void northstar$totem(ClientboundEntityEventPacket packet, CallbackInfo info) { Minecraft mc = Minecraft.getInstance(); if (packet.getEventId() == 35 && mc.level != null) Practice.popped(packet.getEntity(mc.level)); }
}
