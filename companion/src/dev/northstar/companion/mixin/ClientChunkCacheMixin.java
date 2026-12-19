package dev.northstar.companion.mixin;

import dev.northstar.companion.Land;
import net.minecraft.client.multiplayer.ClientChunkCache;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** The game has room for as much land as the server sends. Visited land needs more. */
@Mixin(ClientChunkCache.class)
abstract class ClientChunkCacheMixin {
    @Inject(method = "calculateStorageRange(I)I", at = @At("RETURN"), cancellable = true)
    private static void northstar$room(int distance, CallbackInfoReturnable<Integer> info) { info.setReturnValue(Land.room(info.getReturnValue())); }

    @Inject(method = "updateViewCenter(II)V", at = @At("HEAD"))
    private void northstar$move(int x, int z, CallbackInfo info) { Land.move((ClientChunkCache) (Object) this, x, z); }
}
