package dev.northstar.companion.mixin;

import dev.northstar.companion.Stars;
import net.minecraft.client.server.IntegratedServer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/** A world on this computer loads as far as the player looks. */
@Mixin(IntegratedServer.class)
abstract class IntegratedServerMixin {
    @ModifyArg(method = "tickServer(Ljava/util/function/BooleanSupplier;)V", at = @At(value = "INVOKE", target = "Ljava/lang/Math;max(II)I", ordinal = 0), index = 1)
    private int northstar$far(int own) { return Stars.load(own); }
}
