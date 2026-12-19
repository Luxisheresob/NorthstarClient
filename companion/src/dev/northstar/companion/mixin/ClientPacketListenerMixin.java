package dev.northstar.companion.mixin;

import dev.northstar.companion.Land;
import net.minecraft.client.multiplayer.ClientPacketListener;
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
}
