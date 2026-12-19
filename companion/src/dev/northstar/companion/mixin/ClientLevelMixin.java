package dev.northstar.companion.mixin;

import dev.northstar.companion.Land;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.world.level.ChunkPos;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Land that the server sends again is no longer only remembered. */
@Mixin(ClientLevel.class)
abstract class ClientLevelMixin {
    @Inject(method = "onChunkLoaded(Lnet/minecraft/world/level/ChunkPos;)V", at = @At("HEAD"))
    private void northstar$arrived(ChunkPos at, CallbackInfo info) { Land.arrived(at); }
}
