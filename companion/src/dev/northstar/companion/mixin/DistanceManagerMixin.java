package dev.northstar.companion.mixin;

import dev.northstar.companion.Stars;
import net.minecraft.server.level.DistanceManager;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.ModifyConstant;

/** The list of chunks around a player that are kept loaded ends at 32, too. */
@Mixin(DistanceManager.class)
abstract class DistanceManagerMixin {
    @ModifyConstant(method = "<init>", constant = @Constant(intValue = 32))
    private int northstar$far(int most) { return Math.max(most, Stars.room()); }
}
